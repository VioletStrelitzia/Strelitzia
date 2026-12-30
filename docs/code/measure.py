"""Compare the first draw of two builds using local benchmark samples."""
from dataclasses import dataclass
from statistics import median


@dataclass(frozen=True)
class Measurement:
    document: str
    elapsed_ms: float
    private_kib: int

    def memory_mib(self) -> float:
        return self.private_kib / 1024


def summarize(samples: list[Measurement]) -> str:
    # 先按文档分组，再计算每组的中位数。
    rows = []
    for name in sorted({item.document for item in samples}):
        series = [s for s in samples if s.document == name]
        ready_ms = median(s.elapsed_ms for s in series)
        memory = median(s.memory_mib() for s in series)
        rows.append(f"{name:<16}  {ready_ms:6.1f} ms  {memory:6.2f} MiB")

    return "\n".join(rows)


if __name__ == "__main__":
    example = [
        Measurement("notes.md", 43, 24800),
        Measurement("notes.md", 49, 26200),
        Measurement("records.csv", 65, 35000),
    ]
    print(summarize(example))
