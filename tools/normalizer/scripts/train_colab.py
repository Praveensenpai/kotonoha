"""Train, evaluate, export ONNX, and INT8-quantize kotonoha's T5 normalizer on Colab T4."""

from __future__ import annotations

import difflib
import json
import os

os.environ["USE_TF"] = "0"
os.environ["USE_FLAX"] = "0"
os.environ["TRANSFORMERS_NO_ADVISORY_WARNINGS"] = "1"

import re
import shutil
import subprocess
import time
from pathlib import Path

BASE_MODEL = "sonoisa/t5-base-japanese"
PREFIX = ""
MAX_LEN = 96
RE_KANJI = re.compile(r"[\u4e00-\u9fff]")


def run(cmd: list[str]) -> None:
    print(f"\n>>> {' '.join(cmd)}", flush=True)
    proc = subprocess.run(cmd, check=False, capture_output=True, text=True)
    if proc.stdout:
        print(proc.stdout[-2000:], flush=True)
    if proc.returncode != 0:
        if proc.stderr:
            print(proc.stderr[-3000:], flush=True)
        raise subprocess.CalledProcessError(proc.returncode, cmd)


def install_deps() -> None:
    run(["nvidia-smi"])
    # Check existing torch/cuda first so we keep Colab's preinstalled CUDA build.
    run(
        [
            "pip",
            "install",
            "-q",
            "transformers>=4.46,<4.50",
            "datasets>=2.20",
            "sentencepiece>=0.2",
            "accelerate>=0.34",
            "optimum[onnxruntime]>=1.22",
            "protobuf>=5",
        ]
    )
    run(["pip", "uninstall", "-y", "-q", "diffusers"])


def train_model() -> None:
    import torch
    from datasets import load_dataset
    from transformers import (
        AutoModelForSeq2SeqLM,
        AutoTokenizer,
        DataCollatorForSeq2Seq,
        EarlyStoppingCallback,
        Seq2SeqTrainer,
        Seq2SeqTrainingArguments,
    )

    print(f"CUDA available: {torch.cuda.is_available()}", flush=True)
    if torch.cuda.is_available():
        print(f"GPU: {torch.cuda.get_device_name(0)}", flush=True)

    tokenizer = AutoTokenizer.from_pretrained(BASE_MODEL, use_fast=False)
    model = AutoModelForSeq2SeqLM.from_pretrained(BASE_MODEL)

    raw_ds = load_dataset(
        "json",
        data_files={
            "train": "train.jsonl",
            "validation": "val.jsonl",
            "test": "test.jsonl",
        },
    )
    print(f"Loaded datasets: {raw_ds}", flush=True)

    def preprocess(batch: dict[str, list[str]]) -> dict[str, object]:
        inputs = [PREFIX + s for s in batch["input"]]
        model_inputs = tokenizer(inputs, max_length=MAX_LEN, truncation=True)
        labels = tokenizer(
            text_target=batch["target"], max_length=MAX_LEN, truncation=True
        )
        model_inputs["labels"] = labels["input_ids"]
        return dict(model_inputs)

    tok_ds = raw_ds.map(
        preprocess, batched=True, remove_columns=raw_ds["train"].column_names
    )

    args = Seq2SeqTrainingArguments(
        output_dir="./checkpoints",
        eval_strategy="epoch",
        save_strategy="epoch",
        save_total_limit=2,
        load_best_model_at_end=True,
        metric_for_best_model="eval_loss",
        learning_rate=1e-4,
        lr_scheduler_type="cosine",
        warmup_ratio=0.05,
        per_device_train_batch_size=16,
        per_device_eval_batch_size=16,
        gradient_accumulation_steps=2,
        num_train_epochs=5,
        fp16=False,
        bf16=False,
        max_grad_norm=1.0,
        weight_decay=0.01,
        logging_steps=100,
        predict_with_generate=False,
        report_to="none",
        dataloader_num_workers=2,
    )

    t0 = time.time()
    trainer = Seq2SeqTrainer(
        model=model,
        args=args,
        train_dataset=tok_ds["train"],
        eval_dataset=tok_ds["validation"],
        processing_class=tokenizer,
        data_collator=DataCollatorForSeq2Seq(tokenizer, model=model),
        callbacks=[EarlyStoppingCallback(early_stopping_patience=2)],
    )
    trainer.train()
    print(f"Training done in {(time.time() - t0)/60:.1f} min", flush=True)
    trainer.save_model("./best")
    tokenizer.save_pretrained("./best")


def evaluate_pytorch() -> None:
    import torch
    from transformers import AutoModelForSeq2SeqLM, AutoTokenizer

    device = "cuda" if torch.cuda.is_available() else "cpu"
    tokenizer = AutoTokenizer.from_pretrained("./best", use_fast=False)
    model = AutoModelForSeq2SeqLM.from_pretrained("./best").to(device).eval()

    with open("test.jsonl", encoding="utf-8") as f:
        test_rows = [json.loads(line) for line in f if line.strip()]

    exact = 0
    new_kanji = 0
    clean_total = 0
    clean_exact = 0
    sim_sum = 0.0
    samples: list[tuple[str, str, str]] = []

    with open("predictions.jsonl", "w", encoding="utf-8") as out:
        for row in test_rows:
            enc = tokenizer(
                PREFIX + row["input"],
                return_tensors="pt",
                max_length=MAX_LEN,
                truncation=True,
            ).to(device)
            with torch.no_grad():
                gen = model.generate(**enc, max_new_tokens=MAX_LEN, num_beams=1)
            pred = tokenizer.decode(gen[0], skip_special_tokens=True).strip()
            if pred == row["target"]:
                exact += 1
            if set(RE_KANJI.findall(pred)) - set(RE_KANJI.findall(row["input"])):
                new_kanji += 1
            if row.get("category") == "clean":
                clean_total += 1
                if pred == row["input"]:
                    clean_exact += 1
            sim_sum += difflib.SequenceMatcher(None, pred, row["target"]).ratio()
            samples.append((row["input"], row["target"], pred))
            out.write(
                json.dumps(
                    {
                        "input": row["input"],
                        "target": row["target"],
                        "prediction": pred,
                        "category": row.get("category", "messy"),
                    },
                    ensure_ascii=False,
                )
                + "\n"
            )

    summary = {
        "total": len(test_rows),
        "exact": exact,
        "exact_rate": round(exact / max(1, len(test_rows)), 4),
        "avg_similarity": round(sim_sum / max(1, len(test_rows)), 4),
        "new_kanji_violations": new_kanji,
        "clean_total": clean_total,
        "clean_exact": clean_exact,
    }
    Path("eval_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"EVAL SUMMARY: {json.dumps(summary)}", flush=True)
    for inp, tgt, pred in samples[:20]:
        print(f"IN  : {inp}\nTGT : {tgt}\nPRED: {pred}\n---", flush=True)


def export_and_quantize() -> None:
    for d in ("./onnx_fp32", "./onnx_int8"):
        if os.path.exists(d):
            shutil.rmtree(d)

    run(
        [
            "optimum-cli",
            "export",
            "onnx",
            "--model",
            "./best",
            "--task",
            "text2text-generation-with-past",
            "./onnx_fp32",
        ]
    )
    run(
        [
            "optimum-cli",
            "onnxruntime",
            "quantize",
            "--onnx_model",
            "./onnx_fp32",
            "--avx2",
            "--output",
            "./onnx_int8",
        ]
    )

    # Ensure config & tokenizer artifacts are present inside onnx_int8.
    for name in (
        "config.json",
        "generation_config.json",
        "spiece.model",
        "special_tokens_map.json",
        "tokenizer_config.json",
        "tokenizer.json",
    ):
        src = Path("./best") / name
        dst = Path("./onnx_int8") / name
        if src.exists() and not dst.exists():
            shutil.copy2(src, dst)

    # Smoke-verify quantized ONNX runtime inference & CPU latency.
    from optimum.onnxruntime import ORTModelForSeq2SeqLM
    from transformers import AutoTokenizer

    tok = AutoTokenizer.from_pretrained("./onnx_int8", use_fast=False)
    ort_model = ORTModelForSeq2SeqLM.from_pretrained("./onnx_int8")
    with open("test.jsonl", encoding="utf-8") as f:
        rows = [json.loads(line) for line in f if line.strip()][:10]

    t0 = time.time()
    onnx_preds = []
    for row in rows:
        enc = tok(
            PREFIX + row["input"],
            return_tensors="pt",
            max_length=MAX_LEN,
            truncation=True,
        )
        gen = ort_model.generate(**enc, max_new_tokens=MAX_LEN, num_beams=1)
        pred = tok.decode(gen[0], skip_special_tokens=True).strip()
        onnx_preds.append((row["input"], pred))
    avg_ms = 1000.0 * (time.time() - t0) / max(1, len(rows))
    print(f"ONNX INT8 CPU smoke test ({len(rows)} lines): {avg_ms:.1f} ms/line", flush=True)
    for inp, pred in onnx_preds[:5]:
        print(f"  ONNX: {inp!r} -> {pred!r}", flush=True)

    run(["tar", "-czf", "kotonoha-normalizer-v1.tar.gz", "-C", "./onnx_int8", "."])
    size_mb = Path("kotonoha-normalizer-v1.tar.gz").stat().st_size / (1024 * 1024)
    print(f"PACKAGED kotonoha-normalizer-v1.tar.gz ({size_mb:.1f} MB)", flush=True)
    run(["ls", "-lh", "./onnx_int8"])


def main() -> None:
    install_deps()
    train_model()
    evaluate_pytorch()
    export_and_quantize()
    print("ALL_DONE", flush=True)


if __name__ == "__main__":
    main()
