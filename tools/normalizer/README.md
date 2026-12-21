# kotonoha-normalizer

Dataset builder, `agy -p` labeler, evaluator, and Google Colab T4 notebook for training `sonoisa/t5-base-japanese` as an offline anime subtitle normalizer.

## Workflow

```bash
cd tools/normalizer
uv sync

# 1. Download up to 30 episodes per show (~50 shows via subsink's jimaku_index.json)
uv run koto-norm fetch-subs --max-shows 50 --episodes-per-show 30

# 2. Sample 10,000 diverse lines (65% messy, 25% clean, 10% name/katakana-heavy)
uv run koto-norm sample --total-lines 10000

# 3. Label once via agy -p (test 50 lines first, then remove --limit for full run)
uv run koto-norm label --limit 50 --batch-size 50
uv run koto-norm label --batch-size 50

# 4. Split by show (9,600 train / 300 val / 100 unseen-show test)
uv run koto-norm split --val-lines 300 --test-lines 100

# 5. Train & export INT8 ONNX on Google Colab T4
# Upload data/splits/{train,val,test}.jsonl into notebooks/colab_train_t5.ipynb

# 6. Score predictions.jsonl downloaded from Colab
uv run koto-norm eval --predictions predictions.jsonl
```

## Checks

```bash
uv run ruff check src tests
uv run ruff format --check src tests
uv run mypy src tests
uv run pytest
```
