---
name: RAG Pipelines
description: Build retrieval-augmented generation: chunking, embeddings, vector search, reranking, and evaluation.
version: 1.0.0
author: Auralyne
tags: []
---

# RAG Pipelines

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
| High latency | k too large, no caching, synchronous rerank |
