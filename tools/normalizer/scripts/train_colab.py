"""Train, compare fp32 vs hybrid vs INT8 ONNX, and package kotonoha's T5 normalizer v2."""

from __future__ import annotations

import difflib
import json
import os
import re
import shutil
import subprocess
import time
from pathlib import Path

os.environ["USE_TF"] = "0"
os.environ["USE_FLAX"] = "0"
os.environ["TRANSFORMERS_NO_ADVISORY_WARNINGS"] = "1"

BASE_MODEL = "sonoisa/t5-base-japanese"
PREFIX = ""
MAX_LEN = 96
RE_KANJI = re.compile(r"[\u4e00-\u9fff]")

REGRESSION_LINES = [
    "まっ 詮索はしないよ",
    "ただし それは 公表されている シビュラの仕様が→",
    "う～ん 他に何か…。",
    "終始 司会者の後ろの 窓の外で―",
    "田舎にはならないよね",
    "それ ツナ缶オイルランプやろうと思って 置いといたやつだぞ。",
    "離れてたから… 今はデイビッドのほうが心配",
    "牛いたって タヌキいたって 別に不便じゃないじゃん",
    "デイビッド・マルティネスくん大変 残念ですが遅刻になります",
    "クッ 仲間をやりやがったなー！",
    "山梨のいいとこ巡りをして スタンプをバンバン押しまくり➡",
    "ムギー 私も ちょっと 弾かせてほし…",
]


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
    run(["pip", "uninstall", "-y", "-q", "diffusers"])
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


def norm_punct(text: str) -> str:
    return (
        text.replace("？", "?")
        .replace("！", "!")
        .replace("…", "...")
        .strip()
    )


def score_predictions(
    rows: list[dict[str, object]], preds: list[str]
) -> dict[str, object]:
    exact = 0
    punct_exact = 0
    new_kanji = 0
    clean_total = 0
    clean_exact = 0
    sim_sum = 0.0
    mismatches: list[dict[str, str]] = []

    for row, pred in zip(rows, preds, strict=True):
        inp = str(row["input"])
        tgt = str(row["target"])
        if pred == tgt:
            exact += 1
        if norm_punct(pred) == norm_punct(tgt):
            punct_exact += 1
        else:
            mismatches.append({"input": inp, "target": tgt, "pred": pred})
        if set(RE_KANJI.findall(pred)) - set(RE_KANJI.findall(inp)):
            new_kanji += 1
        if row.get("category") == "clean":
            clean_total += 1
            if norm_punct(pred) == norm_punct(inp):
                clean_exact += 1
        sim_sum += difflib.SequenceMatcher(None, norm_punct(pred), norm_punct(tgt)).ratio()

    return {
        "total": len(rows),
        "raw_exact": exact,
        "punct_exact": punct_exact,
        "avg_similarity": round(sim_sum / max(1, len(rows)), 4),
        "new_kanji_violations": new_kanji,
        "clean_total": clean_total,
        "clean_exact": clean_exact,
        "mismatches": mismatches,
    }


def eval_onnx_variant(
    label: str,
    enc_path: str,
    dec_path: str,
    decp_path: str,
    tok_path: str,
    test_rows: list[dict[str, object]],
) -> tuple[dict[str, object], list[str]]:
    import numpy as np
    import onnxruntime as ort
    from tokenizers import Tokenizer

    tok = Tokenizer.from_file(tok_path)
    so = ort.SessionOptions()
    so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    so.intra_op_num_threads = 2

    enc = ort.InferenceSession(enc_path, so, providers=["CPUExecutionProvider"])
    dec = ort.InferenceSession(dec_path, so, providers=["CPUExecutionProvider"])
    decp = ort.InferenceSession(decp_path, so, providers=["CPUExecutionProvider"])
    dec_out_names = [o.name for o in dec.get_outputs()]
    decp_out_names = [o.name for o in decp.get_outputs()]

    def infer_one(text: str) -> str:
        ids = np.array([tok.encode(PREFIX + text, add_special_tokens=True).ids[:MAX_LEN]], dtype=np.int64)
        mask = np.ones_like(ids, dtype=np.int64)
        hidden = enc.run(None, {"input_ids": ids, "attention_mask": mask})[0]
        out0 = dec.run(
            None,
            {
                "input_ids": np.array([[0]], dtype=np.int64),
                "encoder_attention_mask": mask,
                "encoder_hidden_states": hidden,
            },
        )
        logits = out0[0]
        past = {
            n.replace("present.", "past_key_values."): v
            for n, v in zip(dec_out_names[1:], out0[1:], strict=True)
        }
        nxt = int(np.argmax(logits[0, -1]))
        gen: list[int] = []
        max_new = min(MAX_LEN, len(text) * 2 + 12)
        for _ in range(max_new):
            if nxt == 1:
                break
            gen.append(nxt)
            feed = {
                "input_ids": np.array([[nxt]], dtype=np.int64),
                "encoder_attention_mask": mask,
                **past,
            }
            outk = decp.run(None, feed)
            logits = outk[0]
            for n, v in zip(decp_out_names[1:], outk[1:], strict=True):
                past[n.replace("present.", "past_key_values.")] = v
            nxt = int(np.argmax(logits[0, -1]))
        return str(tok.decode(gen, skip_special_tokens=True)).strip()

    t0 = time.time()
    preds = [infer_one(str(r["input"])) for r in test_rows]
    avg_ms = 1000.0 * (time.time() - t0) / max(1, len(test_rows))
    reg_preds = [infer_one(line) for line in REGRESSION_LINES]

    summary = score_predictions(test_rows, preds)
    summary["label"] = label
    summary["avg_ms_per_line"] = round(avg_ms, 1)
    print(
        f"\n=== {label}: punct_exact={summary['punct_exact']}/100 "
        f"new_kanji={summary['new_kanji_violations']} sim={summary['avg_similarity']} "
        f"clean={summary['clean_exact']}/{summary['clean_total']} {avg_ms:.1f} ms/line ===",
        flush=True,
    )
    print("REGRESSION LINES:", flush=True)
    for inp, out in zip(REGRESSION_LINES, reg_preds, strict=True):
        print(f"  {inp}\n    -> {out}", flush=True)
    return summary, reg_preds


def export_compare_and_package() -> None:
    import torch
    from transformers import AutoModelForSeq2SeqLM, AutoTokenizer

    for d in ("./onnx_fp32", "./onnx_int8", "./pkg_v2"):
        if os.path.exists(d):
            shutil.rmtree(d)

    with open("test.jsonl", encoding="utf-8") as f:
        test_rows = [json.loads(line) for line in f if line.strip()]

    # 1. PyTorch fp32 baseline
    device = "cuda" if torch.cuda.is_available() else "cpu"
    tok_pt = AutoTokenizer.from_pretrained("./best", use_fast=False)
    model_pt = AutoModelForSeq2SeqLM.from_pretrained("./best").to(device).eval()

    def pt_infer(text: str) -> str:
        enc = tok_pt(
            PREFIX + text, return_tensors="pt", max_length=MAX_LEN, truncation=True
        ).to(device)
        with torch.no_grad():
            gen = model_pt.generate(**enc, max_new_tokens=MAX_LEN, num_beams=1)
        return str(tok_pt.decode(gen[0], skip_special_tokens=True)).strip()

    pt_preds = [pt_infer(str(r["input"])) for r in test_rows]
    pt_reg = [pt_infer(line) for line in REGRESSION_LINES]
    pt_summary = score_predictions(test_rows, pt_preds)
    pt_summary["label"] = "pytorch_fp32"
    print(
        f"\n=== pytorch_fp32: punct_exact={pt_summary['punct_exact']}/100 "
        f"new_kanji={pt_summary['new_kanji_violations']} sim={pt_summary['avg_similarity']} "
        f"clean={pt_summary['clean_exact']}/{pt_summary['clean_total']} ===",
        flush=True,
    )
    print("PYTORCH FP32 REGRESSION LINES:", flush=True)
    for inp, out in zip(REGRESSION_LINES, pt_reg, strict=True):
        print(f"  {inp}\n    -> {out}", flush=True)

    # 2. Export fp32 ONNX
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
    tok_json = "/content/tokenizer.json" if Path("/content/tokenizer.json").exists() else "./best/tokenizer.json"
    fp32_sum, fp32_reg = eval_onnx_variant(
        "onnx_fp32_all",
        "./onnx_fp32/encoder_model.onnx",
        "./onnx_fp32/decoder_model.onnx",
        "./onnx_fp32/decoder_with_past_model.onnx",
        tok_json,
        test_rows,
    )

    report = {
        "pytorch_fp32": pt_summary,
        "onnx_fp32_all": fp32_sum,
        "regression_lines": {
            "inputs": REGRESSION_LINES,
            "pytorch_fp32": pt_reg,
            "onnx_fp32_all": fp32_reg,
        },
    }
    Path("eval_compare_v2.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    chosen = "onnx_fp32_all"
    print(f"\nCHOSEN PACKAGE: {chosen}", flush=True)

    pkg = Path("./pkg_v2")
    pkg.mkdir(parents=True, exist_ok=True)
    shutil.copy2("./onnx_fp32/encoder_model.onnx", pkg / "encoder_model.onnx")
    shutil.copy2("./onnx_fp32/decoder_model.onnx", pkg / "decoder_model.onnx")
    shutil.copy2(
        "./onnx_fp32/decoder_with_past_model.onnx", pkg / "decoder_with_past_model.onnx"
    )
    for name in (
        "config.json",
        "generation_config.json",
        "spiece.model",
        "special_tokens_map.json",
        "tokenizer_config.json",
    ):
        src = Path("./best") / name
        if src.exists():
            shutil.copy2(src, pkg / name)
    shutil.copy2(tok_json, pkg / "tokenizer.json")
    Path(pkg / "variant.txt").write_text(chosen + "\n", encoding="utf-8")

    # Also keep exact tarball name for easy download
    run(["tar", "-czf", "kotonoha-normalizer-v2.tar.gz", "-C", "./pkg_v2", "."])
    size_mb = Path("kotonoha-normalizer-v2.tar.gz").stat().st_size / (1024 * 1024)
    print(f"PACKAGED kotonoha-normalizer-v2.tar.gz ({size_mb:.1f} MB)", flush=True)
    run(["ls", "-lh", "./pkg_v2"])


def main() -> None:
    install_deps()
    train_model()
    export_compare_and_package()
    print("ALL_DONE", flush=True)


if __name__ == "__main__":
    main()
