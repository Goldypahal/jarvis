# Distributed Consensus

## Paxos Variants
Multi-Paxos reduces consensus latency by electing a stable leader.

## Raft Leader Election
In the Raft consensus protocol, for a cluster of 5 nodes, the minimum quorum size is 3 nodes. To prevent split votes during elections, Raft uses randomized election timeouts in the range of 150-300 ms.

## Byzantine Fault Tolerance
PBFT guarantees safety and liveness in asynchronous networks with up to (n-1)/3 Byzantine nodes.
