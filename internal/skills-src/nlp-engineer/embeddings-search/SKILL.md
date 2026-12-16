---
name: Embeddings & Search
description: Build semantic search: embedding models, vector indexes, hybrid retrieval, and ranking.
version: 1.0.0
author: Auralyne
tags: []
---

# Embeddings & Search

## Purpose
Find relevant content by meaning, not keywords — the retrieval layer of
modern search and RAG.

## Embedding model selection

| Model | Strengths | Notes |
|-------|-----------|-------|
| OpenAI text-embedding-3 | General, API | Cost per token, data leaves premises |
| bge-large/m3 | Multilingual, open | Strong all-rounder |
| e5-large-v2 | English, open | Good baseline |
| Snowflake Arctic | Long context | Enterprise-friendly |
| Domain fine-tuned | Your data | Best quality, needs training |

Evaluate on YOUR retrieval task — MTEB scores don't transfer perfectly.

## Index selection

| Index | When |
|-------|------|
| HNSW (pgvector, Qdrant, Weaviate) | Default — fast, high recall |
| IVF | Memory-constrained, billion-scale |
| Flat/brute force | <100k vectors, max recall |
| BM25 (Elasticsearch, OpenSearch) | Keyword-heavy, exact terms |

## Hybrid retrieval

```python
def hybrid_search(query, k=10):
    dense = vector_db.search(embed(query), k=k*3)
    sparse = bm25.search(query, k=k*3)
    # Reciprocal Rank Fusion
    scores = defaultdict(float)
    for rank, doc in enumerate(dense):
        scores[doc.id] += 1 / (60 + rank)
    for rank, doc in enumerate(sparse):
        scores[doc.id] += 1 / (60 + rank)
    return sorted(scores.items(), key=lambda x: -x[1])[:k]
```

Dense catches semantic similarity; sparse catches exact terms, codes,
names. Hybrid + reranker is the production standard.

## Reranking

Cross-encoder reranker on top-50-100 candidates → top-k. Big precision gain,
adds ~50-200ms latency. Models: bge-reranker, Cohere Rerank, Jina.

## Query understanding

- **Query expansion**: LLM rewrites vague queries into precise searches.
- **HyDE**: embed hypothetical answer instead of query.
- **Multi-query**: generate 3 query variants, union results.
- **Intent classification**: route keyword queries vs. semantic queries
  differently.

## Evaluation

- Labeled set: query → relevant doc IDs.
- Metrics: recall@k (did relevant appear?), MRR, nDCG.
- A/B test on real user clicks — implicit feedback is ground truth.
