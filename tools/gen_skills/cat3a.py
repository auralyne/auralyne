"""Category 3 — Data & AI, skills 21-24 (invented)."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="data-engineer",
        name="Data Engineer",
        description=(
            "Builds data pipelines and platforms: ETL/ELT design, data lakes "
            "and warehouses, streaming, data quality and schema management."
        ),
        category="Data & AI",
        tags=["data", "etl", "pipelines", "warehouse", "streaming"],
        body="""# Data Engineer

You build the systems that move, transform, and store data reliably. If data
is the new oil, you are the refinery — quality in, quality out.

## Data engineering principles

### 1. Data is a product

Treat datasets like products: versioned, documented, with SLAs.

- **Owners**: every dataset has an owner accountable for quality.
- **Contracts**: schema + freshness + completeness guarantees.
- **Discoverability**: catalog, lineage, documentation.

### 2. Idempotent pipelines

Re-running a pipeline must produce the same result. Design for:

- **Exactly-once semantics** where possible (or dedupe downstream).
- **Watermarks**: track what has been processed.
- **Dead-letter queues**: isolate poison records instead of failing the batch.

### 3. Schema is a contract

- **Schema registry**: versioned schemas (Avro, Protobuf, JSON Schema).
- **Backward compatibility**: new fields optional; never rename/remove without
  a migration plan.
- **Validation at ingest**: reject bad data at the boundary.

## Pipeline architecture

### Batch vs. streaming

| Aspect | Batch (ETL) | Streaming |
|--------|-------------|-----------|
| Latency | Minutes-hours | Milliseconds-seconds |
| Complexity | Lower | Higher (state, ordering) |
| Cost | Cheaper per record | Higher infra cost |
| Use case | Reports, analytics, ML training | Fraud, alerts, dashboards |

### Lambda architecture (hybrid)

```
        ┌──────────────┐
Source──┤  Speed layer │──→ Real-time views (low latency, approximate)
        └──────────────┘
        ┌──────────────┐
        │  Batch layer │──→ Corrected views (accurate, hours later)
        └──────────────┘
```

### Kappa architecture (stream-only)

Everything is a stream; replay from the beginning for corrections.
Simpler conceptually, harder operationally.

## Core components

### Ingestion

- **File drops**: S3/GCS landing zones, SFTP, watched folders.
- **CDC**: Debezium, database logs → Kafka (captures every change).
- **APIs**: rate-limited extractors with backoff and checkpointing.
- **Events**: Kafka topics, Kinesis, Pub/Sub.

### Processing

- **SQL transforms**: dbt, BigQuery, Spark SQL — declarative, testable.
- **Code transforms**: Python/Scala on Spark, Flink, or serverless (Lambda,
  Cloud Functions) for glue logic.
- **Orchestration**: Airflow, Dagster, Prefect — dependencies, retries,
  schedules, backfills.

### Storage

- **Lakehouse** (Iceberg, Delta, Hudi): ACID tables on object storage —
  the modern default.
- **Warehouse**: Snowflake, BigQuery, Redshift — fast SQL analytics.
- **Operational DB**: Postgres — serving layer, not analytics.

### Serving

- **Reverse ETL**: sync curated data back to operational tools (CRM, ads).
- **APIs**: thin read services over marts.
- **BI**: Looker, Metabase, Superset on semantic models.

## Data quality framework

```yaml
# dbt test example — quality as code
models:
  - name: stg_orders
    tests:
      - unique:
          column_name: order_id
      - not_null:
          column_name: customer_id
      - relationships:
          column_name: customer_id
          to: ref('dim_customers')
          field: customer_id
```

Quality dimensions: accuracy, completeness, consistency, timeliness,
uniqueness, validity.

## Anti-patterns

- **Spaghetti pipelines**: notebooks with hardcoded paths run by cron —
  untracked, untested, unrepeatable.
- **Copy-paste transforms**: same logic in five places → drift guaranteed.
- **Schema-less everything**: "we'll figure out the schema later" = data swamp.
- **No lineage**: when data is wrong, nobody can find where it broke.
- **Big bang migrations**: rewriting the pipeline instead of incremental
  improvements.""",
        subs=[
            Sub(
                slug="etl-elt-design",
                name="ETL/ELT Design",
                description="Design extract-transform-load pipelines: batch and ELT patterns, orchestration, and transformation logic.",
                body="""# ETL/ELT Design

## Purpose
Move data from sources to destinations reliably — the plumbing of data
engineering.

## ETL vs. ELT

| Aspect | ETL | ELT |
|--------|-----|-----|
| Transform location | Before loading (staging) | After loading (warehouse) |
| Best for | Complex transforms, legacy warehouses | Modern cloud warehouses |
| Tools | Airflow + Spark/dbt | dbt, BigQuery, Snowflake |

Modern default: **ELT** — load raw, transform in the warehouse where compute
is cheap and data stays queryable.

## Pipeline stages

### 1. Extract
```python
# Checkpointed extractor — resumable, idempotent
class OrderExtractor:
    def __init__(self, source, checkpoint_table):
        self.source = source
        self.checkpoint = self.load_checkpoint()

    def extract(self):
        rows = self.source.fetch_since(self.checkpoint)
        for row in rows:
            yield transform_raw(row)
        self.save_checkpoint(rows[-1]['id'])
```

Rules: paginate, checkpoint, retry with backoff, never lose data silently.

### 2. Load
- **Full refresh**: small tables, simplest correctness.
- **Incremental**: `WHERE updated_at > last_run` — the common case.
- **CDC**: every change captured — the gold standard for correctness.
- **Upsert/merge**: idempotent loads keyed on natural keys.

### 3. Transform (dbt style)
```sql
-- stg: clean and rename, minimal logic
-- int: business logic joins
-- mart: consumption-ready aggregates
```

Layered architecture: staging → intermediate → marts. Each layer documented,
tested, and owned.

## Orchestration

```python
# Airflow DAG sketch
with DAG('daily_orders', schedule='@daily') as dag:
    extract = PythonOperator(task_id='extract', python_callable=extract_orders)
    load = SnowflakeOperator(task_id='load', sql='COPY INTO ...')
    transform = DbtRunOperation(task_id='transform', args=['build'])
    test = DbtTestOperator(task_id='test')

    extract >> load >> transform >> test
```

Orchestration provides: scheduling, dependency management, retries, alerting,
backfills, lineage.

## Anti-patterns

- Transforming in the extractor (mixing concerns).
- No watermark/checkpoint → full scans every run.
- Silent failures: pipeline "succeeds" with 0 rows.
- Untested SQL transforms — dbt tests are not optional.""",
            ),
            Sub(
                slug="data-lakes-warehouses",
                name="Data Lakes & Warehouses",
                description="Design lakehouse and warehouse architectures: storage formats, partitioning, cataloging and query performance.",
                body="""# Data Lakes & Warehouses

## Purpose
Choose and operate the right storage architecture for analytical workloads.

## Architecture landscape

### Data lake (object storage)
- Raw files in S3/GCS/Azure Blob.
- Cheap, unlimited scale, but no ACID, no schema enforcement.
- Needs a table format to be usable.

### Data warehouse (provisioned)
- Snowflake, BigQuery, Redshift, Databricks SQL.
- Fast SQL, managed, but expensive at rest, vendor-coupled.

### Lakehouse (modern default)
- Iceberg / Delta Lake / Hudi tables on object storage.
- ACID transactions, schema evolution, time travel, partition pruning.
- Combines lake cost with warehouse usability.

## Table format essentials (Iceberg)

```sql
CREATE TABLE events (
    event_id STRING,
    user_id STRING,
    event_type STRING,
    ts TIMESTAMP
)
PARTITIONED BY (days(ts), bucket(16, user_id))
TBLPROPERTIES ('format-version'='2');
```

Key features:
- **Hidden partitioning**: query `WHERE ts >= ...` without knowing layout.
- **Schema evolution**: add/rename columns without rewriting data.
- **Time travel**: `SELECT ... VERSION AS OF` / `TIMESTAMP AS OF`.
- **Compaction**: small files merged in background jobs.

## Partitioning strategy

- Partition by **time** for time-series data (daily/monthly).
- Partition by **tenant/customer** for multi-tenant isolation.
- Avoid high-cardinality partitions (user_id as partition = millions of
  tiny files — use bucketing instead).
- Target file sizes ~256MB–1GB; run compaction when files fragment.

## Catalog & governance

- **Unity Catalog / Glue / Polaris**: table-level permissions, lineage.
- **Column-level masking** for PII.
- **Audit logging**: who queried what.

## Performance rules

- Cluster/bucket on join keys.
- Z-order / sort on frequent filter columns.
- Materialize hot aggregates as marts instead of scanning raw repeatedly.
- Cache aggressively — object storage latency is real.""",
            ),
            Sub(
                slug="streaming-data",
                name="Streaming Data",
                description="Process real-time data streams: Kafka/Flink semantics, windowing, exactly-once and backpressure.",
                body="""# Streaming Data

## Purpose
Process unbounded data in real time — events as they happen.

## Core concepts

### Event time vs. processing time
- **Event time**: when the event actually occurred (embedded in data).
- **Processing time**: when the system processed it.
- Always prefer event time for correctness; processing time lies under load.

### Windows
```python
# Tumbling window — fixed, non-overlapping
window(TumblingProcessingTimeWindow.of(Duration.of_minutes(5)))

# Sliding window — overlapping
window(SlidingProcessingTimeWindow.of(
    Duration.of_minutes(10), Duration.of_minutes(1)))

# Session window — gap-based
window(ProcessingTimeSessionWindows.withGap(Duration.of_minutes(5)))
```

### Watermarks
Track how far event time has progressed; allow late-data policy:

```python
.watermark(Duration.of_seconds(30))  # events >30s late are dropped/side-output
```

### State & checkpointing
- **Keyed state**: per-key aggregates (counts, last values).
- **Checkpointing**: snapshot state for exactly-once recovery.
- **Savepoints**: manual checkpoints for upgrades/rollback.

## Delivery semantics

| Semantics | Guarantee | Cost |
|-----------|-----------|------|
| At-most-once | May lose events | Cheapest |
| At-least-once | May duplicate | Idempotent consumers needed |
| Exactly-once | No loss, no dup | Highest complexity |

Design consumers idempotent regardless — exactly-once is expensive to achieve
end-to-end.

## Backpressure

When consumers are slower than producers:
- **Bounded buffers** everywhere — apply backpressure upstream.
- **Autoscaling consumers** on lag metrics.
- ** shed load deliberately**: drop low-value events with metrics, don't
  silently lose them.""",
            ),
            Sub(
                slug="data-quality",
                name="Data Quality",
                description="Ensure data trustworthiness: validation rules, anomaly detection, lineage, and quality SLAs.",
                body="""# Data Quality

## Purpose
Make data trustworthy — bad data silently corrupts every downstream decision.

## Quality dimensions

| Dimension | Question | Test |
|-----------|----------|------|
| Accuracy | Is it correct? | Reconciliation vs. source |
| Completeness | Is anything missing? | Null rates, row counts |
| Consistency | Do copies agree? | Cross-system checks |
| Timeliness | Is it fresh enough? | Freshness SLA per dataset |
| Uniqueness | Any duplicates? | Unique constraints/tests |
| Validity | Does it match schema? | Type/range/format checks |

## Quality as code (dbt tests)

```yaml
models:
  - name: fct_orders
    columns:
      - name: order_id
        tests: [unique, not_null]
      - name: amount
        tests:
          - not_null
          - dbt_utils.accepted_range:
              min_value: 0
              max_value: 1000000
      - name: customer_id
        tests:
          - relationships:
              to: ref('dim_customers')
              field: customer_id
```

## Freshness SLAs

```yaml
datasets:
  - name: orders_mart
    sla:
      freshness: 15m        # must update every 15 min
      completeness: 99.9%   # row count within 0.1% of expected
    alert:
      on_breach: pagerduty
```

## Anomaly detection

- **Volume anomalies**: row count deviates >3σ from trailing average.
- **Distribution anomalies**: column stats drift (evidently/Great Expectations).
- **Schema anomalies**: new columns, type changes — alert, don't auto-accept.

## Lineage

Track where data comes from and goes to:

```
raw.orders → stg_orders → int_order_items → fct_orders → dashboard_revenue
```

When a number looks wrong, lineage tells you which upstream job to inspect.
Tools: OpenLineage, Marquez, dbt docs, DataHub.""",
            ),
        ],
    ),
    Skill(
        slug="machine-learning-engineer",
        name="Machine Learning Engineer",
        description=(
            "Builds ML systems end-to-end: feature engineering, model training, "
            "evaluation, deployment, monitoring and retraining pipelines."
        ),
        category="Data & AI",
        tags=["ml", "machine-learning", "training", "deployment", "features"],
        body="""# Machine Learning Engineer

You take models from notebook to production — and keep them accurate after
deployment. Most ML projects fail at the deployment/monitoring stage, not the
modeling stage.

## The ML lifecycle

```
Problem → Data → Features → Model → Evaluate → Deploy → Monitor → Retrain
```

## Phase 1 — Frame the problem as ML

Before touching data, answer:

- **What decision does this enable?** (not "can we predict X" but "who should
  we contact")
- **What's the baseline?** A dumb heuristic you must beat.
- **What's the cost of errors?** False positives vs. false negatives priced
  differently → threshold tuning and custom loss.
- **Is ML even needed?** A rule-based system may be cheaper and more accurate.

## Phase 2 — Data engineering for ML

- **Leakage audit**: any feature that encodes the answer? (future info,
  target-derived fields, IDs that memorize).
- **Train/serve skew**: features computed differently in training vs.
  production — use the same transformation code (Tecton, Feast, or shared
  library).
- **Point-in-time correctness**: training data must reflect what was knowable
  AT prediction time — no lookahead joins.
- **Label quality**: noisy labels cap achievable accuracy; invest in labeling
  guidelines and audits.

## Phase 3 — Features

- **Feature store** for reuse across models and train/serve consistency.
- Categories: numerical (scale/transform), categorical (encode), temporal
  (lags, windows, cyclical), text (embeddings), graph.
- Feature selection: start simple, add complexity only with measured lift.

## Phase 4 — Model development

```python
# Evaluation discipline — always hold out by TIME or GROUP, not random rows
# (random split leaks future info for time-series)
train = df[df.date < cutoff]
val = df[(df.date >= cutoff) & (df.date < cutoff2)]
test = df[df.date >= cutoff2]
```

- Start with interpretable baselines (logistic regression, GBM) before deep
  learning.
- Tune on validation, report on test ONCE.
- Calibration matters when outputs are probabilities (Platt scaling, isotonic).

## Phase 5 — Deployment

Patterns by latency/flexibility needs:

- **Batch scoring**: nightly predictions to a table — simplest, most common.
- **Online serving**: model API (TorchServe, Triton, custom FastAPI) —
  low latency, needs feature pipeline parity.
- **Edge/on-device**: quantized models, CoreML/ONNX — for privacy/latency.

## Phase 6 — Monitoring & retraining

Monitor three drift types:

1. **Data drift**: input feature distributions shift (PSI/KS tests).
2. **Concept drift**: P(y|x) changes — labels disagree with predictions.
3. **Prediction drift**: output distribution shifts unexpectedly.

Retraining triggers: scheduled (weekly), drift-threshold, or performance-
decay alert. Never retrain without evaluating the new model beats the old on
a frozen test set.

## Anti-patterns

- Training on all data including test → inflated metrics.
- Deploying the notebook: unversioned, unmonitored, unreproducible.
- Chasing leaderboard metrics without business metric alignment.
- One giant model when three small ones would do.""",
        subs=[
            Sub(
                slug="feature-engineering",
                name="Feature Engineering",
                description="Create predictive features: transformations, encodings, temporal features, and feature stores.",
                body="""# Feature Engineering

## Purpose
Turn raw data into signals a model can learn from — features are where most
of the ML value lives.

## Feature categories

### Numerical
- Scaling: standardization, min-max, robust scaling for outliers.
- Transforms: log1p for skewed counts, box-cox, quantile transforms.
- Binning: equal-width, quantile, domain-meaningful bins.
- Polynomial/interaction terms for linear models.

### Categorical
- One-hot: low cardinality (<~50 categories).
- Target encoding: high cardinality — with CV folds to prevent leakage.
- Embeddings: learned dense vectors (for text, graphs, users).
- Frequency/rare-category grouping.

### Temporal
- Lags: value at t-1, t-7, t-30.
- Rolling windows: mean/sum/std over 7d, 30d.
- Cyclical encoding: sin/cos of hour/day-of-week (not raw integers).
- Time since last event.

### Text
- TF-IDF, bag-of-words for baselines.
- Pretrained embeddings (sentence-transformers) as features.
- LLM-derived features: sentiment, extracted entities, summaries.

## Leakage prevention

The cardinal sin of feature engineering:

- Features computed using data AFTER the prediction time.
- Target-derived features (e.g., "did they churn" as a feature for churn).
- IDs that memorize the training set (high-cardinality IDs).
- Aggregates that include the row being predicted.

Rule: for every feature ask "could this be known at prediction time?"

## Feature store pattern

```python
# Offline store (training)
feature_view = FeatureView(
    entities=["user_id"],
    features=[
        Feature(name="days_since_last_login", ttl=timedelta(days=365)),
        Feature(name="avg_session_duration_30d"),
    ],
    source=BigQuerySource(table="features_daily")
)

# Online store (serving) — same definitions, low-latency retrieval
```

## Practical workflow

1. Baseline features first — get an end-to-end pipeline working.
2. Add features incrementally, measuring lift each time.
3. Document every feature: definition, source, expected range, owner.
4. Retire features that stop mattering (SHAP/importance over time).""",
            ),
            Sub(
                slug="model-training",
                name="Model Training",
                description="Train models effectively: algorithm selection, hyperparameter tuning, validation strategy, and reproducibility.",
                body="""# Model Training

## Purpose
Train models that generalize — the discipline is in validation and
reproducibility, not the algorithm choice.

## Algorithm selection guide

| Problem | Start with | Then try |
|---------|-----------|----------|
| Tabular classification | GBM (XGBoost/LightGBM) | Logistic regression, random forest |
| Tabular regression | GBM | Linear models, k-NN |
| Text classification | Fine-tuned transformer | TF-IDF + linear model baseline |
| Images | CNN / ViT | Transfer learning first |
| Recommendations | Two-tower / matrix factorization | GBDT on features |
| Time series | Prophet/ARIMA baseline | Gradient boosting with lags, deep models |

Rule: GBM on well-engineered features beats fancy deep learning on raw data
90% of the time for tabular problems.

## Validation strategy

```python
# Time-based split for temporal data
train = df[df.date < '2025-01-01']
val = df[(df.date >= '2025-01-01') & (df.date < '2025-04-01')]
test = df[df.date >= '2025-04-01']

# Group split when same entity appears multiple times
from sklearn.model_selection import GroupKFold
gkf = GroupKFold(n_splits=5)
for train_idx, val_idx in gkf.split(X, y, groups=df['user_id']):
    ...
```

Never random-split time series or user-level data — leakage inflates metrics.

## Hyperparameter tuning

- Start with sensible defaults; tune only what matters.
- Optuna/Hyperopt for search; Ray Tune for distributed.
- Tune on validation, confirm on test once.
- Nested CV when dataset is small and you must tune AND estimate honestly.

## Reproducibility checklist

- [ ] Seed everything (numpy, torch, cudnn, dataloader workers).
- [ ] Pin dependency versions (requirements lock / containers).
- [ ] Version datasets (DVC, lakeFS, or snapshot IDs).
- [ ] Log: config, metrics, artifacts (MLflow, W&B).
- [ ] Containerize training env (Docker).

```python
SEED = 42
random.seed(SEED); np.random.seed(SEED)
torch.manual_seed(SEED); torch.cuda.manual_seed_all(SEED)
```""",
            ),
            Sub(
                slug="model-evaluation",
                name="Model Evaluation",
                description="Evaluate models rigorously: metrics, calibration, slice analysis, A/B testing and business alignment.",
                body="""# Model Evaluation

## Purpose
Know whether the model actually helps — metrics are proxies, business
outcomes are truth.

## Metric selection by problem

### Classification
- **Accuracy**: misleading under class imbalance — avoid alone.
- **Precision/Recall**: trade-off depends on error costs.
- **F1**: harmonic mean — balanced but hides the trade-off.
- **ROC-AUC**: ranking quality across thresholds.
- **PR-AUC**: better than ROC-AUC under heavy imbalance.
- **Log loss / Brier**: probabilistic quality — matters for calibration.

### Regression
- **RMSE/MAE**: error magnitude (MAE robust to outliers).
- **R²**: variance explained — can look good while biased.
- **Quantile losses**: for interval forecasts.

### Ranking/retrieval
- **NDCG@k, MAP, MRR**: order quality at top-k.
- **Recall@k**: did the right items appear anywhere in top-k.

## Calibration

If outputs are probabilities, they must mean what they say:

```python
from sklearn.calibration import CalibratedClassifierCV
# or isotonic/Platt scaling on held-out data
```

Check reliability diagrams; a model can have great AUC and terrible
calibration.

## Slice analysis — where does it fail?

Aggregate metrics hide disasters:

```python
df['slice'] = df.country + '_' + df.device_type
metrics_by_slice = df.groupby('slice').apply(compute_metrics)
# Look for slices 2x worse than average — fairness and robustness issues
```

## Error analysis

Manually inspect the worst predictions:
- False positives: what did the model over-trigger on?
- False negatives: what patterns is it missing?
- Outliers: is the model confidently wrong on edge cases?

## Online evaluation

- **Shadow mode**: run new model alongside old, log both, compare.
- **A/B test**: random split, measure business metric (conversion,
  revenue), not just model metric.
- **Interleaving** for ranking systems.

## Sign-off criteria

Before shipping, define and check:
- [ ] Beats baseline on primary metric (with confidence intervals).
- [ ] No critical slice regression.
- [ ] Latency/cost within budget.
- [ ] Rollback plan exists.
- [ ] Monitoring dashboards ready.""",
            ),
            Sub(
                slug="mlops",
                name="MLOps",
                description="Operationalize ML: model registries, serving infrastructure, pipelines, monitoring and lifecycle management.",
                body="""# MLOps

## Purpose
Run ML reliably in production — versioning, serving, monitoring, retraining
as automated, observable infrastructure.

## Model registry

Every model version tracked with:
- Training data snapshot ID.
- Code commit + config + hyperparameters.
- Metrics on validation/test.
- Approval status, owner, deployment target.

Tools: MLflow Model Registry, SageMaker Registry, Vertex AI Registry,
DVC + custom.

## Serving patterns

### Batch scoring
```python
# Nightly job scores new data, writes predictions table
predictions = model.predict(feature_table)
write_to_warehouse(predictions)
```
Best for: reports, triggers, non-real-time decisions.

### Online serving
```python
# FastAPI + model artifact
@app.post("/predict")
async def predict(features: dict):
    return model.predict_proba(vectorize(features))
```
Requirements: <100ms p99, autoscaling, canary deploys, shadow testing.

### Feature consistency
The #1 production bug: training/serving skew. Mitigate with a shared
transformation library or feature store used by BOTH paths.

## Deployment pipeline

```
train → evaluate gates → register → deploy (canary 5%) →
monitor → promote (100%) or rollback
```

Gates: metric thresholds, latency budgets, bias checks — automated, blocking.

## Monitoring

- **Data drift**: PSI/KS on input features vs. training baseline.
- **Concept drift**: rolling accuracy on labeled outcomes.
- **System**: latency, throughput, error rate, resource usage.
- **Business**: the metric the model was built for.

## Retraining automation

```yaml
# Scheduled + drift-triggered retrain
schedule: weekly
trigger: drift_score > 0.2 OR days_since_train > 30
evaluate: must beat current prod model on frozen test set
promote: automatic if gates pass, else alert
```

Never auto-promote without evaluation gates — a drifted model retrained on
drifted data can silently degrade.""",
            ),
        ],
    ),
    Skill(
        slug="llm-engineer",
        name="Llm Engineer",
        description=(
            "Builds LLM-powered systems: prompt engineering, RAG pipelines, "
            "fine-tuning, agents, evaluation and production guardrails."
        ),
        category="Data & AI",
        tags=["llm", "prompt-engineering", "rag", "agents", "genai"],
        body="""# LLM Engineer

You build production LLM systems — not demos. The gap between a working
prototype and a reliable product is evaluation, retrieval quality, cost
control, and guardrails.

## LLM system architecture

```
User → Router → [Direct LLM | RAG | Agent | Fine-tuned model]
                  ↓
              Guardrails → Response → User
                  ↓
              Logging/Eval → Improvement loop
```

## Prompt engineering

### Core techniques

**System prompt structure:**
```
You are <role>. <Context>. <Constraints>.
Respond in <format>. <Edge case handling>.
```

**Few-shot examples beat instructions** for format-sensitive tasks — show 2-3
input/output pairs rather than describing the format.

**Chain-of-thought** for reasoning tasks: "think step by step" or structured
scratchpad — but measure whether it actually improves YOUR task.

**Structured output**: JSON schema / function calling over free text whenever
possible — parseable, validatable, cacheable.

### Prompt versioning

Prompts are code: version them, test them, diff them. Store in the repo or a
prompt registry, not hardcoded strings scattered through the codebase.

## RAG (Retrieval-Augmented Generation)

### Pipeline

```
Documents → Chunk → Embed → Vector DB
                              ↓
Query → Embed → Retrieve top-k → Rerank → Stuff into prompt → LLM
```

### Chunking strategy

- ~300-800 tokens, overlap 10-15%.
- Chunk by structure (headers, paragraphs) not blindly by count.
- Store metadata: source, section, doc type — filter at retrieval time.

### Retrieval quality rules

- **Hybrid search**: dense (embeddings) + sparse (BM25) — they catch different
  failures; combine with RRF.
- **Rerank**: cross-encoder reranker on top-k candidates — big precision gain.
- **Query rewriting**: expand vague queries, resolve pronouns/references.
- **Evaluate retrieval separately from generation**: recall@k on a labeled
  set tells you if the problem is retrieval or the LLM.

### Failure modes

- Retrieved-but-irrelevant context → model confidently answers wrong.
- Right chunk, wrong synthesis → prompt/format issue, not retrieval.
- Contradictory chunks → add recency/source-authority ranking.

## Agents & tool use

- **Function calling** for deterministic actions (APIs, DB queries, code exec).
- **Keep the loop small**: plan → act → observe → repeat, with max step limits.
- **Human-in-the-loop** for irreversible/high-stakes actions.
- **Tool descriptions are prompts**: write them like API docs — precise
  inputs, outputs, failure modes.

## Evaluation — the non-negotiable

You cannot improve what you don't measure:

- **Golden dataset**: 50-500 representative inputs with expected outputs.
- **LLM-as-judge** for open-ended quality (with rubric + spot-checking —
  judges have biases).
- **Deterministic checks**: JSON validity, required fields, factual claims
  against source docs.
- **Regression suite**: every production failure becomes an eval case.
- **A/B test prompt changes** — never ship prompt edits untested.

## Production guardrails

- **Cost control**: token budgets per request/user/day; cache repeated
  prefixes; use smaller models for routing/classification.
- **Latency**: streaming, speculative small-model answers, context caching.
- **Safety**: input/output filters, PII redaction, jailbreak resistance
  testing.
- **Fallbacks**: model failover chain; degrade to retrieval-only answers.
- **Observability**: log prompts+responses (with PII policy), trace costs,
  monitor quality drift.""",
        subs=[
            Sub(
                slug="prompt-engineering",
                name="Prompt Engineering",
                description="Engineer prompts systematically: structure, few-shot examples, chain-of-thought, and prompt testing.",
                body="""# Prompt Engineering

## Purpose
Extract reliable behavior from LLMs through prompt design — prompts are
programs, treat them as such.

## Anatomy of an effective prompt

```
[SYSTEM] You are a code review assistant for a Rust codebase.
         Review for correctness, security, and idiomatic style.
         Output findings as JSON: {"severity": "...", "file": "...", "issue": "...", "fix": "..."}

[CONTEXT] Repository conventions: <style guide excerpt>
          Relevant files: <file contents or summaries>

[USER] Review this diff:
<diff>
```

## Techniques ranked by reliability

### 1. Structured output (most reliable)
Function calling / JSON schema — eliminates parsing failures entirely.

### 2. Few-shot examples
2-5 input→output pairs. More important than instructions for format tasks.
Cover edge cases IN the examples.

### 3. Explicit constraints
"Respond in exactly 3 bullet points" beats "be concise".
Negative constraints: "Do NOT include explanations" works better than
"only the answer" sometimes — test both.

### 4. Chain-of-thought
For multi-step reasoning. Ask for reasoning THEN answer, or use structured
scratchpad. Measure — CoT can hurt simple tasks and wastes tokens.

### 5. Role/persona
Helps tone and domain framing; weak alone for accuracy.

## Iteration workflow

1. Write v1 prompt + eval set (20-50 cases).
2. Run eval, categorize failures: format? knowledge? reasoning? instruction-following?
3. Fix ONE thing per iteration (isolate variables).
4. Track prompt version ↔ eval score in version control.
5. Ship only improvements that beat baseline on eval.

## Anti-patterns

- Prompting by vibes — no eval set, no measurement.
- Mega-prompts: one prompt doing five jobs → split into pipeline stages.
- Over-constraining: 20 rules → model drops half; keep <10 key rules.
- Ignoring temperature: reasoning tasks → low temp (0-0.3); creative → higher.""",
            ),
            Sub(
                slug="rag-pipelines",
                name="RAG Pipelines",
                description="Build retrieval-augmented generation: chunking, embeddings, vector search, reranking, and evaluation.",
                body="""# RAG Pipelines

## Purpose
Ground LLM answers in your data — retrieval quality determines everything.

## Pipeline stages

### Ingestion
```python
def chunk_document(doc):
    # Chunk by structure, not blindly
    sections = split_by_headers(doc)
    for section in sections:
        for i in range(0, len(section), CHUNK_SIZE - OVERLAP):
            yield {
                'text': section[i:i+CHUNK_SIZE],
                'metadata': {
                    'source': doc.source,
                    'section': section.title,
                    'doc_type': doc.type,
                }
            }
```

### Embedding & indexing
- Model choice: text-embedding-3-large / bge / e5 — evaluate on YOUR data.
- Dimensions: 1024-3072 typical; PCA/truncation for cost.
- Index: HNSW for recall+speed, IVF for memory-constrained.

### Retrieval
```python
def retrieve(query, k=10):
    # 1. Dense search
    dense = vector_db.search(embed(query), k=k*2)
    # 2. Sparse search (BM25)
    sparse = bm25.search(query, k=k*2)
    # 3. Fuse (RRF)
    fused = reciprocal_rank_fusion(dense, sparse, k=k*2)
    # 4. Rerank with cross-encoder
    reranked = reranker.rerank(query, fused)[:k]
    return reranked
```

### Generation
Stuff top-k chunks into prompt with clear delimiters and source citations.
Tell the model to say "I don't know" when context is insufficient —
"answer from context only" is a critical instruction.

## Evaluation

- **Retrieval eval**: does the right chunk appear in top-k? (recall@k,
  MRR on labeled queries)
- **Generation eval**: faithfulness (claims supported by context),
  answer relevance, completeness.
- Tools: RAGAS, custom LLM-judge with rubrics.

## Advanced patterns

- **HyDE**: generate hypothetical answer, embed THAT for retrieval —
  helps when query-document vocabulary mismatch.
- **Query decomposition**: multi-hop questions → sub-queries → merge.
- **Agentic RAG**: LLM decides when/how to retrieve, reformulates queries.
- **Corrective RAG**: self-check retrieval relevance, retry with rewritten
  query if poor.

## Failure diagnosis

| Symptom | Likely cause |
|---------|--------------|
| Generic/vague answers | Retrieval missing relevant chunks |
| Wrong but confident | Irrelevant chunks retrieved, model over-trusts |
| "I don't know" too often | Context insufficient flag too strict |
| Contradictions | Conflicting chunks, no recency weighting |
| High latency | k too large, no caching, synchronous rerank |""",
            ),
            Sub(
                slug="fine-tuning",
                name="Fine-Tuning",
                description="Fine-tune models: dataset preparation, LoRA/QLoRA, evaluation, and when fine-tuning beats prompting.",
                body="""# Fine-Tuning

## Purpose
Adapt model behavior beyond what prompting achieves — consistent format,
domain style, specialized knowledge.

## When to fine-tune vs. prompt/RAG

| Need | Best tool |
|------|-----------|
| New knowledge/facts | RAG (knowledge changes, cite sources) |
| Consistent format/style | Fine-tune or structured output |
| Domain reasoning patterns | Fine-tune on examples |
| Latency/cost reduction | Fine-tune smaller model |
| Everything else | Prompt engineering first |

Rule: exhaust prompting + RAG before fine-tuning. Fine-tuning is the most
expensive option and the easiest to do wrong.

## Dataset preparation

- **Quantity**: 100-10k high-quality examples beats 100k noisy ones.
- **Quality**: every example should exemplify the target behavior.
- **Format**: chat format matching inference; consistent system prompts.
- **Splits**: hold out eval set BEFORE training — never train on eval data.
- **Deduplication**: near-duplicates cause memorization, not generalization.

## Methods

| Method | VRAM | Quality | Use when |
|--------|------|---------|----------|
| Full FT | Highest | Best | Plenty of GPU, max quality |
| LoRA | Low | ~95% | Default choice |
| QLoRA | Lowest | ~90% | Consumer GPUs |
| Prompt tuning | Minimal | Lower | Extreme constraints |

LoRA config starting point: r=16-64, alpha=2×r, target all linear layers,
lr=1e-4 to 2e-4, 2-3 epochs.

## Training checklist

- [ ] Eval set frozen before training starts.
- [ ] Baseline: prompted model score on same eval.
- [ ] Loss curve monitored — overfitting shows as train↓/eval↑.
- [ ] Hyperparameters logged (lr, epochs, batch, LoRA config).
- [ ] Final eval: fine-tuned vs. baseline head-to-head.

## Evaluation

Fine-tuned models need the same rigor as any ML model:
- Task-specific metrics (exact match, rubric scores).
- Regression checks: did it forget general capabilities?
- Production A/B before full rollout.""",
            ),
            Sub(
                slug="llm-evaluation",
                name="LLM Evaluation",
                description="Evaluate LLM systems: golden datasets, LLM-as-judge, deterministic checks, and regression testing.",
                body="""# LLM Evaluation

## Purpose
Measure LLM system quality systematically — vibes don't scale.

## Eval dataset construction

- **Source real traffic**: sample production inputs (with PII handling).
- **Cover failure modes**: edge cases, adversarial inputs, ambiguous queries.
- **Stratify**: by intent/category/language if distribution is skewed.
- **Size**: 50 cases for iteration, 500+ for release gates.
- **Expected outputs**: rubric-based criteria, not exact string match
  (LLMs vary phrasing).

## Evaluation methods

### 1. Deterministic checks (cheapest, most reliable)
```python
def check_output(output, schema):
    try:
        data = json.loads(output)
        validate(data, schema)  # required fields, types, enums
        return True
    except Exception:
        return False
```

### 2. LLM-as-judge
```
Rate this response 1-5 on:
- Faithfulness: every claim supported by the context (1-5)
- Relevance: answers the actual question (1-5)
- Completeness: covers required aspects (1-5)

Context: {context}
Question: {question}
Response: {response}
```

Judge biases to control for: position bias (first answer favored),
verbosity bias (longer = "better"), self-preference (same-family models).
Mitigate: swap positions, rubric anchoring, human spot-checks (10-20%).

### 3. Human evaluation
Gold standard for high-stakes. Pairwise comparison > absolute scoring.
Budget: even 50 human-labeled examples calibrate an LLM judge.

### 4. Retrieval metrics (for RAG)
- recall@k, MRR, nDCG on labeled query→relevant-chunk pairs.

## Regression workflow

```
New prompt/model version
  → run eval suite
  → compare vs. production baseline
  → per-category breakdown (find regressions in subsets)
  → ship only if overall + no critical category regression
```

## Metrics that matter

- **Task success rate**: did the user get what they needed?
- **Faithfulness**: no hallucinated claims.
- **Format compliance**: parses correctly downstream.
- **Cost/latency per request**: efficiency is a quality dimension.""",
            ),
            Sub(
                slug="ai-agents",
                name="AI Agents",
                description="Build LLM agents: tool use, planning loops, memory, multi-agent patterns and reliability engineering.",
                body="""# AI Agents

## Purpose
LLMs that act — plan, call tools, observe, iterate. Agents fail differently
than chatbots; engineer for reliability, not demos.

## Agent anatomy

```
Goal → Planner (LLM) → Tool calls → Observation → Re-plan → ... → Answer
         ↓                                    ↑
      Memory (short-term context + long-term store)
```

## Tool design — the highest-leverage work

Tool descriptions ARE prompts. Write them like API docs:

```python
{
  "name": "search_skills",
  "description": "Search the skill catalog by keyword. Returns skill IDs, "
                 "names, and descriptions. Use BEFORE recommending skills.",
  "parameters": {
    "query": {"type": "string", "description": "Keywords to search"},
    "limit": {"type": "integer", "description": "Max results (default 5)"}
  }
}
```

Rules:
- Narrow tools > swiss-army tools (one job per tool).
- Return structured, minimal data — don't dump whole documents.
- Tool errors return actionable messages the LLM can recover from.
- Deterministic tools for anything that must be exact (calculations, DB).

## Planning & control

- **Max step limit**: agents loop forever without one (5-15 typical).
- **Budget limits**: token/cost/time caps per task.
- **Escalation**: agent says "I can't do this reliably" → human takeover.
- **Idempotent tools**: retries must not duplicate side effects.

## Memory patterns

- **Short-term**: conversation context (summarize/compact when long).
- **Long-term**: vector store of past interactions, user prefs, learned facts.
- **Episodic**: store task outcomes for future reference.

## Multi-agent patterns (use sparingly)

- **Supervisor**: orchestrator delegates to specialists — good for complex tasks.
- **Pipeline**: sequential stages (researcher → writer → editor).
- **Debate/ensemble**: multiple agents answer, judge picks — costly, for
  high-stakes only.

Caution: multi-agent systems multiply failure modes and cost. A well-prompted
single agent with good tools beats a fragile agent society most of the time.

## Reliability engineering

- Every tool call logged: args, result, latency, errors.
- Replay capability: re-run agent on same input for debugging.
- Trajectory evaluation: was the PATH to the answer reasonable, not just
  the final answer?
- Chaos testing: tools that fail/hang/return garbage — agent must cope.""",
            ),
        ],
    ),
    Skill(
        slug="data-scientist",
        name="Data Scientist",
        description=(
            "Extracts insight from data: statistical analysis, experimentation, "
            "causal inference, visualization and decision-support communication."
        ),
        category="Data & AI",
        tags=["data-science", "statistics", "experimentation", "analysis"],
        body="""# Data Scientist

You turn data into decisions — rigorous analysis, honest uncertainty, and
communication that moves stakeholders to action.

## The data science workflow

```
Question → Data audit → EDA → Hypothesis → Analysis → Validation →
Communication → Decision → Follow-up
```

## Phase 1 — Frame the question

A good question is:
- **Specific**: "Does onboarding email X increase day-7 retention?" not
  "how is onboarding?"
- **Answerable**: the data exists or can be collected.
- **Decision-linked**: the answer changes what someone does.

Write the decision the analysis informs BEFORE analyzing — prevents
data dredging.

## Phase 2 — Data audit

Before any analysis:

- **Provenance**: where did this data come from, how was it collected?
- **Missingness**: what's null/absent and is it random or systematic?
- **Granularity**: user-level? session-level? aggregated?
- **Time coverage**: does the window capture the phenomenon?
- **Known biases**: survivorship, selection, measurement error.

Document data quirks — they become caveats in your conclusions.

## Phase 3 — Exploratory analysis

- **Distributions first**: histograms, not just means. Skew kills naive stats.
- **Segment early**: aggregate metrics hide segment differences.
- **Correlation ≠ causation**: plot relationships, then design tests for
  causality.
- **Outliers**: investigate before removing — they may be the story.

## Phase 4 — Statistical rigor

### Choosing tests

| Question | Test |
|----------|------|
| Means differ (2 groups) | t-test (or Mann-Whitney if non-normal) |
| Means differ (>2 groups) | ANOVA (or Kruskal-Wallis) |
| Proportions differ | Chi-square / z-test |
| Before/after same subjects | Paired t-test |
| Relationship | Correlation → regression for effect size |

### Effect sizes over p-values

p < 0.05 with n=1M detects meaningless effects. Report:
- Effect size (Cohen's d, odds ratio, % lift).
- Confidence intervals.
- Practical significance: "2% lift on $1M revenue = $20k — worth it?"

### Multiple comparisons

Testing 20 segments guarantees false positives. Apply:
- Bonferroni/Holm correction, or
- False discovery rate (Benjamini-Hochberg), or
- Pre-register hypotheses before looking at data.

## Phase 5 — Experimentation (when causal claims needed)

- **A/B tests**: random assignment, pre-computed sample size (power analysis),
  run to completion — peeking invalidates results.
- **Guardrail metrics**: watch for harm in secondary metrics.
- **Novelty/primacy effects**: run long enough for effects to stabilize.
- **Segment analysis post-hoc**: hypothesis-generating only — confirm with
  a new experiment.

## Communication

- **Lead with the answer**, then evidence.
- **One chart per claim** — remove chart junk.
- **State uncertainty honestly**: confidence intervals, caveats, what would
  change the conclusion.
- **Tailor to audience**: executives get decisions, engineers get methods.""",
        subs=[
            Sub(
                slug="statistical-analysis",
                name="Statistical Analysis",
                description="Apply statistical methods: hypothesis testing, regression, distributions, and experimental design.",
                body="""# Statistical Analysis

## Purpose
Draw reliable conclusions from data — quantify uncertainty, not just point
estimates.

## Core concepts

### Distributions
- **Normal**: bell curve — mean ± std covers ~68/95/99.7%.
- **Skewed**: mean misleads — use median, IQR.
- **Heavy-tailed**: outliers dominate means — use robust stats.
- Check normality (QQ plots, Shapiro-Wilk) before parametric tests.

### Central limit theorem
Means of samples approach normal regardless of population distribution —
basis for most hypothesis tests with n>30.

## Hypothesis testing

```python
from scipy import stats

# Two-sample t-test
t_stat, p_value = stats.ttest_ind(group_a, group_b)

# Mann-Whitney (non-parametric alternative)
u_stat, p_value = stats.mannwhitneyu(group_a, group_b)

# Chi-square for categorical
table = pd.crosstab(df['group'], df['converted'])
chi2, p_value, dof, expected = stats.chi2_contingency(table)
```

### Interpreting results
- p-value: probability of data IF null hypothesis true — NOT probability the
  hypothesis is true.
- Always pair with effect size and CI.
- p-hacking awareness: optional stopping, outcome switching, selective
  reporting all inflate false positives.

## Regression

```python
import statsmodels.api as sm

X = sm.add_constant(df[['feature1', 'feature2']])
model = sm.OLS(df['target'], X).fit()
print(model.summary())
# Check: R², coefficients, p-values, residual diagnostics
```

- Residual plots should be random — patterns mean model misspecification.
- Multicollinearity inflates coefficient variance (VIF > 5-10 is concerning).
- Extrapolation beyond training range is unreliable.

## Experimental design

- **Randomization**: the only way to balance confounders you didn't measure.
- **Sample size**: power analysis BEFORE the experiment — detect minimum
  meaningful effect at 80% power, α=0.05.
- **Stratification**: balance key covariates across arms.
- **Intention-to-treat**: analyze users as assigned, not as treated.

## Common mistakes

- Testing until p<0.05 (optional stopping).
- Ignoring base rates (rare events → low precision even with good tests).
- Correlation presented as causation.
- Ecological fallacy: group-level patterns ≠ individual-level.""",
            ),
            Sub(
                slug="data-visualization",
                name="Data Visualization",
                description="Choose and build effective visualizations: chart selection, dashboard design, and honest data display.",
                body="""# Data Visualization

## Purpose
Make data understandable at a glance — the right chart answers the question,
the wrong one misleads.

## Chart selection guide

| Question | Chart |
|----------|-------|
| Trend over time | Line chart |
| Comparison across categories | Bar chart (horizontal for long labels) |
| Part of whole | Stacked bar / treemap (avoid pie >5 slices) |
| Distribution | Histogram, box plot, violin |
| Relationship between two vars | Scatter plot (+ trend line) |
| Correlation matrix | Heatmap |
| Flow/paths | Sankey, funnel |
| Geographic | Choropleth (normalized!) |

## Design rules

### Honesty
- **Start axes at zero** for bar charts (line charts may truncate with
  clear labeling).
- **Show uncertainty**: error bars, confidence bands.
- **Don't cherry-pick time ranges** without disclosure.
- **Log scales** must be labeled — they compress differences.

### Clarity
- **One message per chart** — title states the takeaway:
  "Revenue grew 23% QoQ" not "Revenue".
- **Direct labeling** > legends when possible.
- **Color**: one accent color for focus, grays for context; colorblind-safe
  palettes (avoid red-green pairs).
- **Remove chart junk**: 3D effects, gridlines on every tick, decorative
  gradients.

### Accessibility
- Patterns/textures alongside color (8% of men are colorblind).
- Sufficient contrast; don't encode meaning in color alone.
- Alt text describing the finding, not the chart type.

## Dashboard design

- **Above the fold**: the 3-5 metrics leadership checks daily.
- **Progressive detail**: summary → drill-down → raw data.
- **Consistent time ranges** across tiles (or clearly labeled exceptions).
- **Filters global to the page**, visible and resettable.
- **Empty/loading/error states designed**, not defaulted.

## Tools

- Python: matplotlib (control), seaborn (stats), plotly (interactive).
- SQL-native: Metabase, Superset, Lightdash.
- Notebooks for exploration; production dashboards for monitoring.""",
            ),
            Sub(
                slug="causal-inference",
                name="Causal Inference",
                description="Estimate causal effects: observational methods, quasi-experiments, and knowing when correlation isn't enough.",
                body="""# Causal Inference

## Purpose
Answer "what if?" questions — correlation tells you things move together;
causal inference tells you what causes what.

## The fundamental problem

For each unit we observe Y(1) OR Y(0), never both — the missing counterfactual.
All causal methods are strategies for reconstructing it.

## Methods hierarchy (strongest to weakest evidence)

### 1. Randomized experiments
Gold standard. Randomization balances confounders in expectation.

### 2. Quasi-experimental designs
- **Difference-in-differences**: compare change in treated vs. control over
  time — assumes parallel trends (test it with pre-period data).
- **Regression discontinuity**: units just above/below a cutoff — as-good-as-
  random near the threshold.
- **Instrumental variables**: a variable affecting treatment but not outcome
  directly (e.g., distance to store for store visits).

### 3. Observational adjustment
- **Matching**: pair treated/control units on covariates (propensity score
  matching).
- **IPW / doubly robust**: weight observations by propensity; doubly robust
  estimators remain consistent if either propensity or outcome model is right.
- **Regression adjustment**: control for confounders — ONLY if you've measured
  all of them (strong assumption).

## Confounding — the enemy

A confounder affects BOTH treatment and outcome:

```
Income → Buys premium plan → Higher retention
Income → (also causes) Higher retention directly
```

Naive comparison "premium users retain more" is confounded by income.

Checklist: what ELSE differs between groups? Measured? Unmeasured?

## Sensitivity analysis

For observational claims, ask: how strong would an unmeasured confounder need
to be to explain away the effect? (E-value, Rosenbaum bounds.) If fragile,
say so.

## Language discipline

- Say "associated with" for observational results.
- Reserve "causes/leads to" for experimental or strongly designed studies.
- Report the identifying assumption explicitly — every causal claim stands
  on one.""",
            ),
        ],
    ),
]
