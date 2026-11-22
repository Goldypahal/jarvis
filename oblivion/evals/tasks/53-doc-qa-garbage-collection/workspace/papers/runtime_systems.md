# Runtime Systems

## Generational Garbage Collection
Young objects that survive 3 collection cycles are promoted to the tenured generation.

## Goroutine Work-Stealing
The M:N scheduler implements work-stealing dequeues to balance thread workloads.

## JIT Deoptimization
On speculative assumption failure, the runtime deoptimizes machine code back to bytecode.
