# Database Internals

## LSM-Trees vs B-Trees
LSM-trees optimize for write-heavy workloads through sequential append logs and compaction.

## Consistent Hashing
Partitioning distributes keys using MurmurHash3 across a 32-bit consistent hashing ring. For vector indexing, the HNSW graph uses M=16 neighbors and efConstruction=64 search depth.

## MVCC Isolation Levels
Snapshot isolation prevents dirty reads, non-repeatable reads, and phantom reads.
