# Resources

Measured on signet (333,000 blocks, 26 GB) with every module running, on 8 cores and 12 GB of memory. Mainnet disk sizes are estimates scaled from these measurements and from published chain sizes.

| Part | Memory at rest | CPU at rest | Disk on mainnet | First run |
|---|---|---|---|---|
| node | 2.2 GB + cache | under 1% | ~1 TB, +80 GB a year | sync: all cores; days on an SSD, weeks on a hard disk |
| Fulcrum | 2.3 GB | under 1% | 250–400 GB | index: up to 5 cores and 4 GB; 1.5 hours on signet, days on mainnet |
| mempool explorer | 0.4 GB | ~1% | 5–20 GB | — |
| data | 0.4 GB | none | ~400 GB | export: ~2 cores, 0.5 GB; 5.5 minutes on signet |
| mempool events | under 0.1 GB | none | a few GB a month | — |
| notebook | 0.1 GB, up to 4 GB in queries | none | — | — |
| monitoring | 0.5 GB | ~2% | ~10 GB a year | — |
| **everything** | **~6 GB** | **~6% of one core** | **~1.7–1.9 TB** | |

| Machine | Fits |
|---|---|
| 4 cores, 8 GB, 2 TB | `use personal` |
| 4 cores or more, 16 GB, 4 TB | `use research` or `full` |

`./workbench up` gives the node's cache the memory the modules leave, sizes Fulcrum's cache to the machine (1, 2 or 4 GB), and warns when memory or disk run short. A hard disk works but makes the first sync take weeks.
