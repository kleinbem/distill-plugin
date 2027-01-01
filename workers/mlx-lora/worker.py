#!/usr/bin/env python3
"""Process-isolated Apple Silicon MLX LoRA SFT + Stage-2 DPO + SafeTensors fusion worker.

Spawned on demand by `mesh-distill`'s Rust `TrainerSupervisor` in its own Unix process
group (`process_group(0)`). On incoming local Mesh-LLM inference, the Rust supervisor
sends SIGKILL to the process group and reaps it synchronously so Metal unified memory is
reclaimed immediately (`0 MB` idle GPU footprint).
"""

from __future__ import annotations

import contextlib
import importlib.util
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time
from collections.abc import Mapping
from pathlib import Path
from typing import Any

with contextlib.nullcontext():
    _gate0_src = Path(__file__).resolve().parents[2] / "benchmarks" / "gate0" / "src"
    if _gate0_src.is_dir():
        _gate0_src_str = str(_gate0_src)
        if not sys.path or sys.path[0] != _gate0_src_str:
            sys.path.insert(0, _gate0_src_str)
    from mesh_moa_distill.worker_common import (
        MlxProfile,
        StageTelemetry,
        WorkerJobEnvelope,
        WorkerMetrics,
        clear_in_progress_stage,
        collect_trainer_versions,
        emit_progress,
        is_positive_int,
        matches_in_progress_stage,
        read_json_dict,
        read_stage_stamp_telemetry,
        run_worker_cli,
        sha256_file,
        spec_digest,
        write_in_progress_stage,
        write_selected_adapter,
        write_stage_stamp,
        write_worker_metrics,
    )

_MLX_TRAINER_PACKAGES: tuple[str, ...] = ("mlx", "mlx-lm")

_MISSING_MODULE_RE = re.compile(
    r"ModuleNotFoundError:\s+No module named ['\"]([^'\"]+)['\"]"
)
_MLX_ITER_RE = re.compile(r"Iter\s+(\d+):\s+Train loss\s+([0-9]+(?:\.[0-9]+)?)")
_MLX_TOKENS_SEC_RE = re.compile(r"Tokens/sec\s+([0-9]+(?:\.[0-9]+)?)")
_MLX_PEAK_MEM_GB_RE = re.compile(
    r"peak(?:\s+mem(?:ory)?)?[:\s]+([0-9]+(?:\.[0-9]+)?)\s*GB", re.IGNORECASE
)

_SAFETENSORS_DTYPE_BYTES: dict[str, int] = {
    "BOOL": 1,
    "U8": 1,
    "I8": 1,
    "F8_E5M2": 1,
    "F8_E4M3": 1,
    "I16": 2,
    "U16": 2,
    "F16": 2,
    "BF16": 2,
    "I32": 4,
    "U32": 4,
    "F32": 4,
    "I64": 8,
    "U64": 8,
    "F64": 8,
}


def _adapter_weights_file(adapter_dir: Path) -> Path | None:
    for name in ("adapters.safetensors", "adapter_model.safetensors"):
        cand = adapter_dir / name
        if cand.is_file():
            return cand
    return None


def _adapter_matches_spec(adapter_dir: Path, expected_digest: str) -> bool:
    if _adapter_weights_file(adapter_dir) is None:
        return False
    if not (adapter_dir / "adapter_config.json").is_file():
        return False
    stamp = read_json_dict(adapter_dir / "worker_stage.json")
    return stamp is not None and stamp.get("spec_sha256") == expected_digest


def _probe_unified_memory_bytes() -> int | None:
    if sys.platform == "darwin":
        try:
            out = subprocess.check_output(
                ["/usr/sbin/sysctl", "-n", "hw.memsize"],
                stderr=subprocess.DEVNULL,
                timeout=3,
            )
            return int(out.decode("utf-8").strip())
        except (OSError, subprocess.SubprocessError, ValueError):
            pass
    try:
        pages = os.sysconf("SC_PHYS_PAGES")
        page_size = os.sysconf("SC_PAGE_SIZE")
        if is_positive_int(pages) and is_positive_int(page_size):
            return pages * page_size
    except (AttributeError, OSError, ValueError):
        pass
    return None


def select_mlx_profile(
    requested_seq_len: int, mem_bytes: int | None = None
) -> MlxProfile:
    """Select bounded Apple Silicon unified-memory LoRA parameters."""
    detected = _probe_unified_memory_bytes() if mem_bytes is None else mem_bytes
    gib = (detected / (1024**3)) if detected else 16.0
    if gib < 16.0:
        return MlxProfile(
            preset="apple-uma-8gb",
            num_layers=8,
            batch_size=1,
            max_seq_len=min(requested_seq_len, 1024),
        )
    if gib < 32.0:
        return MlxProfile(
            preset="apple-uma-16gb",
            num_layers=16,
            batch_size=1,
            max_seq_len=min(requested_seq_len, 2048),
        )
    return MlxProfile(
        preset="apple-uma-32gb+",
        num_layers=24,
        batch_size=2,
        max_seq_len=requested_seq_len,
    )


def _read_mlx_chat_rows(jsonl_path: Path) -> list[str]:
    rows: list[str] = []
    with jsonl_path.open("r", encoding="utf-8") as fh:
        for raw_line in fh:
            stripped = raw_line.strip()
            if not stripped:
                continue
            parsed: object = json.loads(stripped)
            if not isinstance(parsed, dict) or not isinstance(
                parsed.get("messages"), list
            ):
                raise TypeError(f"{jsonl_path} contains row without `messages` list")
            rows.append(
                json.dumps({"messages": parsed["messages"]}, ensure_ascii=False)
            )
    return rows


def _write_train_valid_split(
    data_dir: Path, train_rows: list[str], valid_rows: list[str]
) -> tuple[int, int]:
    data_dir.mkdir(parents=True, exist_ok=True)
    (data_dir / "train.jsonl").write_text(
        "\n".join(train_rows) + "\n", encoding="utf-8"
    )
    (data_dir / "valid.jsonl").write_text(
        "\n".join(valid_rows) + "\n", encoding="utf-8"
    )
    return len(train_rows), len(valid_rows)


def _carve_validation_split(rows: list[str]) -> tuple[list[str], list[str]]:
    if len(rows) <= 2:
        return rows, [rows[-1]]
    val_count = max(1, len(rows) // 20)
    return rows[:-val_count], rows[-val_count:]


def stage_mlx_chat_dataset(
    sft_jsonl: Path, data_dir: Path, *, val_jsonl: Path | None = None
) -> tuple[int, int]:
    """Split `train_sft.jsonl` (`{"messages": ...}`) into MLX `train.jsonl` + `valid.jsonl`."""
    rows = _read_mlx_chat_rows(sft_jsonl)
    if not rows:
        raise ValueError(f"{sft_jsonl} contains zero training examples")

    if val_jsonl is not None:
        val_rows = _read_mlx_chat_rows(val_jsonl)
        if not val_rows:
            raise ValueError(f"{val_jsonl} contains zero validation examples")
        train_rows, valid_rows = rows, val_rows
    else:
        train_rows, valid_rows = _carve_validation_split(rows)
    return _write_train_valid_split(data_dir, train_rows, valid_rows)


def build_mlx_lora_config(
    *,
    base_model: str,
    data_dir: Path,
    adapter_dir: Path,
    train_examples: int,
    valid_examples: int | None = None,
    epochs: int,
    learning_rate: float,
    lora_r: int,
    lora_alpha: int,
    profile: MlxProfile,
    resume_adapter_file: Path | None = None,
    save_every: int | None = None,
) -> dict[str, object]:
    """Build a YAML-1.2-compatible JSON config dictionary for `mlx_lm` LoRA training."""
    val_count = train_examples if valid_examples is None else valid_examples
    smaller_split = max(1, min(train_examples, val_count))
    batch_size = max(1, min(profile.batch_size, smaller_split))
    val_batches = min(4, max(1, val_count // batch_size))
    iters = max(4, math.ceil((train_examples * max(1, epochs)) / max(1, batch_size)))
    scale = round(float(lora_alpha) / float(max(1, lora_r)), 4)
    effective_save_every = save_every if is_positive_int(save_every) else max(10, iters)
    cfg: dict[str, object] = {
        "model": base_model,
        "train": True,
        "fine_tune_type": "lora",
        "data": str(data_dir),
        "seed": 42,
        "num_layers": profile.num_layers,
        "batch_size": batch_size,
        "iters": iters,
        "val_batches": val_batches,
        "learning_rate": float(learning_rate),
        "steps_per_report": 5,
        "steps_per_eval": max(10, iters),
        "save_every": effective_save_every,
        "adapter_path": str(adapter_dir),
        "max_seq_length": profile.max_seq_len,
        "grad_checkpoint": profile.grad_checkpoint,
        "mask_prompt": True,
        "lora_parameters": {
            "rank": lora_r,
            "dropout": 0.05,
            "scale": scale,
        },
    }
    if resume_adapter_file is not None:
        cfg["resume_adapter_file"] = str(resume_adapter_file)
    return cfg


def _parse_mlx_telemetry_line(line: str, telemetry: StageTelemetry) -> None:
    tps_match = _MLX_TOKENS_SEC_RE.search(line)
    if tps_match is not None:
        telemetry.record_tokens_per_sec(float(tps_match.group(1)))
    mem_match = _MLX_PEAK_MEM_GB_RE.search(line)
    if mem_match is not None:
        gb = float(mem_match.group(1))
        if math.isfinite(gb) and gb > 0.0:
            # mlx_lm divides peak bytes by 1e9 (decimal GB); convert to MiB.
            telemetry.record_peak_mem_mib(
                round(gb * 1_000_000_000.0 / (1024.0 * 1024.0))
            )


def _run_mlx_subprocess(
    cmd: list[str],
    *,
    progress_stage: str | None = None,
    total_iters: int | None = None,
    telemetry: StageTelemetry | None = None,
) -> int:
    missing_mod: str | None = None
    with subprocess.Popen(
        cmd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    ) as proc:
        if proc.stdout is None:
            raise RuntimeError("subprocess stdout pipe unavailable")
        for line in proc.stdout:
            sys.stderr.write(line)
            sys.stderr.flush()
            match = _MISSING_MODULE_RE.search(line)
            if match is not None:
                missing_mod = match.group(1)
            if telemetry is not None:
                _parse_mlx_telemetry_line(line, telemetry)
            if progress_stage is not None:
                iter_match = _MLX_ITER_RE.search(line)
                if iter_match is not None:
                    step = int(iter_match.group(1))
                    loss_val = float(iter_match.group(2))
                    emit_progress(
                        progress_stage,
                        completed=step,
                        total=total_iters,
                        loss=loss_val,
                        message=f"iter {step}/{total_iters}"
                        if total_iters
                        else f"iter {step}",
                    )
        rc = proc.wait()
    if rc != 0 and missing_mod is not None:
        raise ModuleNotFoundError(f"No module named '{missing_mod}'", name=missing_mod)
    return rc


def _mlx_module_cmd(subcommand: str) -> list[str]:
    if importlib.util.find_spec(f"mlx_lm.{subcommand}") is not None:
        return [sys.executable, "-m", f"mlx_lm.{subcommand}"]
    return [sys.executable, "-m", "mlx_lm", subcommand]


def run_mlx_lora(
    config_path: Path,
    *,
    progress_stage: str | None = None,
    total_iters: int | None = None,
    telemetry: StageTelemetry | None = None,
) -> int:
    cmd = [*_mlx_module_cmd("lora"), "--config", str(config_path)]
    return _run_mlx_subprocess(
        cmd,
        progress_stage=progress_stage,
        total_iters=total_iters,
        telemetry=telemetry,
    )


def run_mlx_fuse(base_model: str, adapter_dir: Path, fused_dir: Path) -> int:
    fused_dir.parent.mkdir(parents=True, exist_ok=True)
    if fused_dir.exists():
        shutil.rmtree(fused_dir)
    cmd = [
        *_mlx_module_cmd("fuse"),
        "--model",
        base_model,
        "--adapter-path",
        str(adapter_dir),
        "--save-path",
        str(fused_dir),
        "--de-quantize",
    ]
    return _run_mlx_subprocess(cmd)


def _ensure_compat_adapter_filenames(adapter_dir: Path) -> None:
    mlx_weights = adapter_dir / "adapters.safetensors"
    peft_weights = adapter_dir / "adapter_model.safetensors"
    if mlx_weights.is_file() and not peft_weights.exists():
        shutil.copy2(mlx_weights, peft_weights)
    elif peft_weights.is_file() and not mlx_weights.exists():
        shutil.copy2(peft_weights, mlx_weights)


def _is_valid_safetensors_tensor_meta(meta: object, data_len: int) -> bool:
    if not isinstance(meta, dict):
        return False
    offsets = meta.get("data_offsets")
    dtype = meta.get("dtype")
    shape = meta.get("shape")
    if (
        not isinstance(offsets, list)
        or len(offsets) != 2
        or not isinstance(dtype, str)
        or dtype not in _SAFETENSORS_DTYPE_BYTES
        or not isinstance(shape, list)
    ):
        return False
    start, end = offsets[0], offsets[1]
    if (
        not isinstance(start, int)
        or isinstance(start, bool)
        or not isinstance(end, int)
        or isinstance(end, bool)
        or start < 0
        or end < start
        or end > data_len
    ):
        return False
    expected_bytes = _SAFETENSORS_DTYPE_BYTES[dtype]
    for dim in shape:
        if not isinstance(dim, int) or isinstance(dim, bool) or dim < 0:
            return False
        expected_bytes *= dim
    return end - start == expected_bytes


def _is_valid_safetensors_file(path: Path) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    try:
        size = path.stat().st_size
        if size < 10:
            return False
        with path.open("rb") as fh:
            header_len = int.from_bytes(fh.read(8), "little")
            if (
                header_len == 0
                or header_len > 16 * 1024 * 1024
                or 8 + header_len > size
            ):
                return False
            header_raw = fh.read(header_len)
        header: object = json.loads(header_raw.decode("utf-8"))
        if not isinstance(header, dict):
            return False
        data_len = size - (8 + header_len)
        tensor_count = 0
        for key, meta in header.items():
            if key == "__metadata__":
                continue
            if not _is_valid_safetensors_tensor_meta(meta, data_len):
                return False
            tensor_count += 1
        return tensor_count > 0
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return False


def adapter_resume_path(adapter_dir: Path) -> Path | None:
    """Return the latest valid SafeTensors checkpoint file inside `adapter_dir`."""
    if not adapter_dir.is_dir() or adapter_dir.is_symlink():
        return None
    cand = adapter_dir / "adapters.safetensors"
    if _is_valid_safetensors_file(cand):
        return cand
    numbered: list[tuple[int, Path]] = []
    for entry in adapter_dir.iterdir():
        if entry.name.endswith("_adapters.safetensors"):
            prefix = entry.name.removesuffix("_adapters.safetensors")
            if prefix.isdigit():
                numbered.append((int(prefix), entry))
    numbered.sort(key=lambda item: item[0], reverse=True)
    for _step, entry in numbered:
        if _is_valid_safetensors_file(entry):
            return entry
    fallback = _adapter_weights_file(adapter_dir)
    if fallback is not None and _is_valid_safetensors_file(fallback):
        return fallback
    return None


def _resolve_mlx_model_source(base_model: str, base_model_revision: str | None) -> str:
    if not base_model_revision:
        return base_model
    if Path(base_model).exists():
        raise RuntimeError(
            f"base_model_revision '{base_model_revision}' cannot be enforced on local path '{base_model}'"
        )
    try:
        from huggingface_hub import (  # pyright: ignore[reportMissingImports]
            snapshot_download,
        )
    except ImportError as exc:
        raise RuntimeError(
            f"base_model_revision '{base_model_revision}' requires huggingface_hub.snapshot_download for MLX"
        ) from exc
    return str(snapshot_download(repo_id=base_model, revision=base_model_revision))


def _write_mlx_worker_metrics(
    out_dir: Path,
    elapsed_secs: float,
    *,
    max_seq_len: int,
    train_sft_sha256: str,
    val_sft_sha256: str | None = None,
    train_dpo_sha256: str | None = None,
    tokens_per_sec: float | None = None,
    peak_mem_mib: int | None = None,
) -> None:
    write_worker_metrics(
        out_dir,
        WorkerMetrics(
            trainer_versions=collect_trainer_versions(_MLX_TRAINER_PACKAGES),
            elapsed_secs=elapsed_secs,
            max_seq_len=max_seq_len,
            train_sft_sha256=train_sft_sha256,
            val_sft_sha256=val_sft_sha256,
            train_dpo_sha256=train_dpo_sha256,
            tokens_per_sec=tokens_per_sec,
            peak_mem_mib=peak_mem_mib,
        ),
    )


def _sft_stage_digest(
    job: WorkerJobEnvelope,
    profile: MlxProfile,
    train_sft_sha256: str,
    val_sft_sha256: str,
) -> str:
    spec = job.spec
    return spec_digest(
        {
            "backend": "mlx-lora",
            "job_id": job.job_id,
            "stage": "sft",
            "base_model": spec.base_model,
            "base_model_revision": spec.base_model_revision,
            "preset": profile.preset,
            "train_sft_sha256": train_sft_sha256,
            "val_sft_sha256": val_sft_sha256,
            "max_seq_len": profile.max_seq_len,
            "lora_r": spec.lora_r,
            "lora_alpha": spec.lora_alpha,
            "learning_rate": spec.learning_rate,
            "sft_epochs": spec.sft_epochs,
        }
    )


def _run_mlx_sft_stage(
    job: WorkerJobEnvelope,
    resolved_model: str,
    profile: MlxProfile,
    sft_digest: str,
    val_sft_path: Path | None,
    telemetry: StageTelemetry,
) -> Path:
    spec = job.spec
    sft_dir = spec.output_dir / "sft"
    sft_adapter = sft_dir / "adapter"
    if _adapter_matches_spec(sft_adapter, sft_digest):
        telemetry.merge_from(read_stage_stamp_telemetry(sft_adapter))
        emit_progress("sft", message="resumed cached MLX SFT adapter")
        return sft_adapter

    can_resume_mid_stage = (
        matches_in_progress_stage(sft_dir, sft_digest)
        and not (sft_adapter / "worker_stage.json").exists()
    )
    partial_resume = (
        adapter_resume_path(sft_adapter)
        if (can_resume_mid_stage and sft_adapter.is_dir())
        else None
    )
    if (not can_resume_mid_stage or partial_resume is None) and sft_adapter.exists():
        shutil.rmtree(sft_adapter)

    write_in_progress_stage(sft_dir, sft_digest)
    sft_data_dir = sft_dir / "mlx_data"
    train_count, valid_count = stage_mlx_chat_dataset(
        spec.train_sft_path, sft_data_dir, val_jsonl=val_sft_path
    )
    sft_adapter.mkdir(parents=True, exist_ok=True)
    cfg = build_mlx_lora_config(
        base_model=resolved_model,
        data_dir=sft_data_dir,
        adapter_dir=sft_adapter,
        train_examples=train_count,
        valid_examples=valid_count,
        epochs=spec.sft_epochs,
        learning_rate=spec.learning_rate,
        lora_r=spec.lora_r,
        lora_alpha=spec.lora_alpha,
        profile=profile,
        resume_adapter_file=partial_resume,
        save_every=spec.checkpoint_interval_steps,
    )
    cfg_path = sft_dir / "mlx_lora_config.yaml"
    cfg_path.write_text(json.dumps(cfg, indent=2) + "\n", encoding="utf-8")
    raw_iters = cfg["iters"]
    sft_iters = raw_iters if isinstance(raw_iters, int) else 4
    emit_progress(
        "sft",
        completed=0,
        total=sft_iters,
        message=f"starting MLX SFT ({profile.preset})",
    )
    stage_tel = StageTelemetry()
    sft_rc = run_mlx_lora(
        cfg_path,
        progress_stage="sft",
        total_iters=sft_iters,
        telemetry=stage_tel,
    )
    if sft_rc != 0:
        raise RuntimeError(f"mlx_lm lora SFT exited with {sft_rc}")
    _ensure_compat_adapter_filenames(sft_adapter)
    if (
        _adapter_weights_file(sft_adapter) is None
        or not (sft_adapter / "adapter_config.json").is_file()
    ):
        raise RuntimeError(f"mlx_lm lora produced incomplete adapter at {sft_adapter}")
    write_stage_stamp(sft_adapter, sft_digest, telemetry=stage_tel)
    telemetry.merge_from(read_stage_stamp_telemetry(sft_adapter))
    clear_in_progress_stage(sft_dir)
    return sft_adapter


def load_mlx_dpo_pairs(dpo_jsonl: Path) -> list[dict[str, object]]:
    """Load and validate prepared `#3298` DPO preference pairs for Apple Silicon MLX."""
    if not dpo_jsonl.is_file():
        raise FileNotFoundError(f"train_dpo_path not found: {dpo_jsonl}")
    pairs: list[dict[str, object]] = []
    with dpo_jsonl.open("r", encoding="utf-8") as fh:
        for line_no, raw in enumerate(fh, start=1):
            stripped = raw.strip()
            if not stripped:
                continue
            row = json.loads(stripped)
            if not isinstance(row, dict):
                raise TypeError(
                    f"DPO row {line_no} in {dpo_jsonl} must be a JSON object"
                )
            prompt_msgs = row.get("prompt_messages")
            chosen = row.get("chosen")
            rejected = row.get("rejected")
            if (
                not isinstance(prompt_msgs, list)
                or not prompt_msgs
                or not isinstance(chosen, str)
                or not isinstance(rejected, str)
                or not chosen.strip()
                or not rejected.strip()
            ):
                raise ValueError(
                    f"DPO row {line_no} in {dpo_jsonl} requires non-empty prompt_messages, chosen, and rejected"
                )
            pairs.append(
                {
                    "prompt_messages": prompt_msgs,
                    "chosen": chosen,
                    "rejected": rejected,
                }
            )
    if not pairs:
        raise ValueError(f"train_dpo_path contains no valid DPO pairs: {dpo_jsonl}")
    return pairs


def _dpo_stage_digest(
    job: WorkerJobEnvelope,
    profile: MlxProfile,
    sft_digest: str,
    train_dpo_sha256: str,
) -> str:
    spec = job.spec
    return spec_digest(
        {
            "backend": "mlx-lora-dpo",
            "job_id": job.job_id,
            "stage": "dpo",
            "base_model": spec.base_model,
            "base_model_revision": spec.base_model_revision,
            "sft_digest": sft_digest,
            "preset": profile.preset,
            "train_dpo_sha256": train_dpo_sha256,
            "max_seq_len": profile.max_seq_len,
            "lora_r": spec.lora_r,
            "lora_alpha": spec.lora_alpha,
            "dpo_beta": spec.dpo_beta,
            "dpo_learning_rate": spec.dpo_learning_rate,
            "dpo_epochs": spec.dpo_epochs,
        }
    )


def _format_mlx_dpo_pair_tokens(
    tokenizer: Any,
    pair: Mapping[str, object],
    max_seq_len: int,
) -> tuple[list[int], list[int], int]:
    """Tokenize `(prompt + chosen, prompt + rejected, prompt_len)` bounded to `max_seq_len`."""
    raw_msgs = pair["prompt_messages"]
    prompt_msgs: list[dict[str, object]] = (
        [dict(m) for m in raw_msgs if isinstance(m, Mapping)]
        if isinstance(raw_msgs, list)
        else []
    )
    chosen = str(pair["chosen"])
    rejected = str(pair["rejected"])
    apply_chat = getattr(tokenizer, "apply_chat_template", None)
    encode = tokenizer.encode
    if callable(apply_chat):
        prompt_text = str(
            apply_chat(prompt_msgs, tokenize=False, add_generation_prompt=True)
        )
        chosen_text = str(
            apply_chat(
                [*prompt_msgs, {"role": "assistant", "content": chosen}],
                tokenize=False,
                add_generation_prompt=False,
            )
        )
        rejected_text = str(
            apply_chat(
                [*prompt_msgs, {"role": "assistant", "content": rejected}],
                tokenize=False,
                add_generation_prompt=False,
            )
        )
    else:
        prompt_text = "\n".join(
            f"{m.get('role', 'user')}: {m.get('content', '')}" for m in prompt_msgs
        )
        chosen_text = f"{prompt_text}\nassistant: {chosen}"
        rejected_text = f"{prompt_text}\nassistant: {rejected}"

    prompt_ids = [int(t) for t in encode(prompt_text)]
    chosen_ids = [int(t) for t in encode(chosen_text)][:max_seq_len]
    rejected_ids = [int(t) for t in encode(rejected_text)][:max_seq_len]
    prompt_len = min(
        len(prompt_ids), max(1, min(len(chosen_ids), len(rejected_ids)) - 1)
    )
    return chosen_ids, rejected_ids, prompt_len


def run_mlx_dpo(
    *,
    base_model: str,
    sft_adapter_dir: Path,
    dpo_adapter_dir: Path,
    pairs: list[dict[str, object]],
    max_seq_len: int,
    dpo_beta: float,
    dpo_learning_rate: float,
    dpo_epochs: int,
    checkpoint_interval_steps: int | None = None,
    telemetry: StageTelemetry | None = None,
) -> int:
    """Run single-copy Bradley-Terry DPO over LoRA parameters on Apple Silicon MLX."""
    import mlx.core as mx  # pyright: ignore[reportMissingImports]
    import mlx.optimizers as optim  # pyright: ignore[reportMissingImports]
    import mlx_lm  # pyright: ignore[reportMissingImports]
    from mlx import nn  # pyright: ignore[reportMissingImports]
    from mlx.utils import tree_flatten  # pyright: ignore[reportMissingImports]

    model, tokenizer = mlx_lm.load(base_model, adapter_path=str(sft_adapter_dir))
    encoded_pairs = [
        _format_mlx_dpo_pair_tokens(tokenizer, pair, max_seq_len) for pair in pairs
    ]

    def _seq_logprob(mod: Any, token_ids: list[int], prompt_len: int) -> Any:
        if len(token_ids) <= prompt_len:
            return mx.array(0.0, dtype=mx.float32)
        inputs = mx.array([token_ids[:-1]], dtype=mx.int32)
        targets = mx.array(token_ids[prompt_len:], dtype=mx.int32)
        logits = mod(inputs)[0, prompt_len - 1 :, :].astype(mx.float32)
        log_probs = logits - mx.logsumexp(logits, axis=-1, keepdims=True)
        idx = mx.arange(targets.shape[0])
        return mx.sum(log_probs[idx, targets])

    # Precompute frozen SFT reference log-probs once so unified memory holds only one model copy.
    ref_logps: list[tuple[float, float]] = []
    for chosen_ids, rejected_ids, prompt_len in encoded_pairs:
        rc = float(_seq_logprob(model, chosen_ids, prompt_len).item())
        rr = float(_seq_logprob(model, rejected_ids, prompt_len).item())
        ref_logps.append((rc, rr))

    model.freeze()
    for _name, module in model.named_modules():
        if hasattr(module, "lora_a") and hasattr(module, "lora_b"):
            module.unfreeze(keys=["lora_a", "lora_b"])

    optimizer = optim.Adam(learning_rate=dpo_learning_rate)

    def _loss_fn(
        mod: Any,
        chosen_ids: list[int],
        rejected_ids: list[int],
        prompt_len: int,
        ref_c: float,
        ref_r: float,
    ) -> Any:
        pol_c = _seq_logprob(mod, chosen_ids, prompt_len)
        pol_r = _seq_logprob(mod, rejected_ids, prompt_len)
        margin = dpo_beta * ((pol_c - ref_c) - (pol_r - ref_r))
        return nn.losses.binary_cross_entropy(
            margin, mx.array(1.0, dtype=mx.float32), with_logits=True
        )

    loss_and_grad = nn.value_and_grad(model, _loss_fn)
    dpo_adapter_dir.mkdir(parents=True, exist_ok=True)
    src_cfg = sft_adapter_dir / "adapter_config.json"
    if src_cfg.is_file():
        shutil.copy2(src_cfg, dpo_adapter_dir / "adapter_config.json")

    total_steps = max(1, len(encoded_pairs) * max(1, dpo_epochs))
    step = 0
    for _epoch in range(max(1, dpo_epochs)):
        for (chosen_ids, rejected_ids, prompt_len), (ref_c, ref_r) in zip(
            encoded_pairs, ref_logps, strict=True
        ):
            t_step = time.monotonic()
            loss, grads = loss_and_grad(
                model, chosen_ids, rejected_ids, prompt_len, ref_c, ref_r
            )
            optimizer.update(model, grads)
            mx.eval(model.parameters(), optimizer.state, loss)
            step += 1
            dt = max(1e-6, time.monotonic() - t_step)
            if telemetry is not None:
                telemetry.record_tokens_per_sec(
                    (len(chosen_ids) + len(rejected_ids)) / dt
                )
                peak_fn = getattr(mx, "get_peak_memory", None) or getattr(
                    getattr(mx, "metal", None), "get_peak_memory", None
                )
                if callable(peak_fn):
                    raw_peak = peak_fn()
                    if isinstance(raw_peak, (int, float)) and raw_peak > 0:
                        telemetry.record_peak_mem_mib(
                            round(float(raw_peak) / (1024 * 1024))
                        )
            emit_progress(
                "dpo",
                completed=step,
                total=total_steps,
                loss=float(loss.item()),
                message=f"dpo step {step}/{total_steps}",
            )
            if (
                checkpoint_interval_steps is not None
                and checkpoint_interval_steps > 0
                and step % checkpoint_interval_steps == 0
            ):
                weights = dict(tree_flatten(model.trainable_parameters()))
                mx.save_safetensors(
                    str(dpo_adapter_dir / "adapters.safetensors"), weights
                )

    weights = dict(tree_flatten(model.trainable_parameters()))
    mx.save_safetensors(str(dpo_adapter_dir / "adapters.safetensors"), weights)
    return 0


def _run_mlx_dpo_stage(
    job: WorkerJobEnvelope,
    resolved_model: str,
    profile: MlxProfile,
    sft_adapter: Path,
    dpo_digest: str,
    train_dpo_path: Path,
    telemetry: StageTelemetry,
) -> Path:
    spec = job.spec
    dpo_dir = spec.output_dir / "dpo"
    dpo_adapter = dpo_dir / "adapter"
    if _adapter_matches_spec(dpo_adapter, dpo_digest):
        telemetry.merge_from(read_stage_stamp_telemetry(dpo_adapter))
        emit_progress("dpo", message="resumed cached MLX DPO adapter")
        return dpo_adapter

    pairs = load_mlx_dpo_pairs(train_dpo_path)
    if dpo_adapter.exists():
        shutil.rmtree(dpo_adapter)
    write_in_progress_stage(dpo_dir, dpo_digest)
    dpo_adapter.mkdir(parents=True, exist_ok=True)
    emit_progress(
        "dpo",
        completed=0,
        total=len(pairs) * max(1, spec.dpo_epochs),
        message=f"starting MLX DPO ({len(pairs)} pairs, beta={spec.dpo_beta})",
    )
    stage_tel = StageTelemetry()
    dpo_rc = run_mlx_dpo(
        base_model=resolved_model,
        sft_adapter_dir=sft_adapter,
        dpo_adapter_dir=dpo_adapter,
        pairs=pairs,
        max_seq_len=profile.max_seq_len,
        dpo_beta=spec.dpo_beta,
        dpo_learning_rate=spec.dpo_learning_rate,
        dpo_epochs=spec.dpo_epochs,
        checkpoint_interval_steps=spec.checkpoint_interval_steps,
        telemetry=stage_tel,
    )
    if dpo_rc != 0:
        raise RuntimeError(f"MLX DPO exited with {dpo_rc}")
    _ensure_compat_adapter_filenames(dpo_adapter)
    if (
        _adapter_weights_file(dpo_adapter) is None
        or not (dpo_adapter / "adapter_config.json").is_file()
    ):
        raise RuntimeError(f"MLX DPO produced incomplete adapter at {dpo_adapter}")
    write_stage_stamp(dpo_adapter, dpo_digest, telemetry=stage_tel)
    telemetry.merge_from(read_stage_stamp_telemetry(dpo_adapter))
    clear_in_progress_stage(dpo_dir)
    return dpo_adapter


def _run_mlx_fuse_stage(
    job: WorkerJobEnvelope, resolved_model: str, final_adapter: Path
) -> None:
    fused_dir = job.spec.output_dir / "export" / "fused-safetensors"
    emit_progress(
        "fuse", completed=0, total=1, message="fusing MLX adapter to SafeTensors"
    )
    fuse_rc = run_mlx_fuse(resolved_model, final_adapter, fused_dir)
    if fuse_rc != 0:
        raise RuntimeError(f"mlx_lm fuse exited with {fuse_rc}")
    emit_progress("fuse", completed=1, total=1, message="fused SafeTensors ready")


def run_worker_job(envelope: WorkerJobEnvelope | Mapping[str, object]) -> None:
    """Execute MLX SFT, optional Stage-2 DPO, and SafeTensors fusion stages."""
    t0 = time.monotonic()
    job = (
        envelope
        if isinstance(envelope, WorkerJobEnvelope)
        else WorkerJobEnvelope.from_dict(envelope)
    )
    resolved_model = _resolve_mlx_model_source(
        job.spec.base_model, job.spec.base_model_revision
    )
    profile = select_mlx_profile(job.spec.max_seq_len)
    val_sft_path = job.spec.require_valid_val_sft_path()
    train_dpo_path = job.spec.train_dpo_path
    if train_dpo_path is not None:
        load_mlx_dpo_pairs(train_dpo_path)
    train_sft_sha256 = (
        sha256_file(job.spec.train_sft_path)
        if job.spec.train_sft_path.is_file()
        else ""
    )
    val_sft_sha256 = sha256_file(val_sft_path) if val_sft_path is not None else ""
    train_dpo_sha256 = (
        sha256_file(train_dpo_path)
        if (train_dpo_path is not None and train_dpo_path.is_file())
        else None
    )
    mlx_telemetry = StageTelemetry()

    sft_digest = _sft_stage_digest(job, profile, train_sft_sha256, val_sft_sha256)
    sft_adapter = _run_mlx_sft_stage(
        job, resolved_model, profile, sft_digest, val_sft_path, mlx_telemetry
    )

    if train_dpo_path is not None and train_dpo_sha256 is not None:
        dpo_digest = _dpo_stage_digest(job, profile, sft_digest, train_dpo_sha256)
        final_adapter = _run_mlx_dpo_stage(
            job,
            resolved_model,
            profile,
            sft_adapter,
            dpo_digest,
            train_dpo_path,
            mlx_telemetry,
        )
    else:
        final_adapter = sft_adapter
        if (job.spec.output_dir / "dpo").exists():
            shutil.rmtree(job.spec.output_dir / "dpo")

    _run_mlx_fuse_stage(job, resolved_model, final_adapter)
    write_selected_adapter(job.spec.output_dir, job.job_id, final_adapter)
    _write_mlx_worker_metrics(
        job.spec.output_dir,
        time.monotonic() - t0,
        max_seq_len=profile.max_seq_len,
        train_sft_sha256=train_sft_sha256,
        val_sft_sha256=val_sft_sha256 or None,
        train_dpo_sha256=train_dpo_sha256,
        tokens_per_sec=mlx_telemetry.mean_tokens_per_sec(),
        peak_mem_mib=mlx_telemetry.peak_mem_mib or None,
    )


def main() -> int:
    return run_worker_cli(run_worker_job, backend="mlx")


if __name__ == "__main__":
    raise SystemExit(main())
