# 让缓存为下一次可见操作服务

<a id="cache-replay"></a>
[访问序列](../measurements/2026-12-31-replay.json) · [离线实现](../../benchmarks/replay.py) · [交互比较](../performance/dashboard.html)

想象你在一本教材中顺序翻阅几十页，期间六次回到同一份两页讲义。顺序读取把很多只用一次的页面带进缓存。简单地增加缓存容量会延长它们的驻留，也可能推迟释放其他文档。

## 预算与代价

对每次请求记录文档临时编号、页码、冷存字节、重建微秒数及是否直接可见。轨迹采用这五个整数的数组。例如 `[2,9,1094400,42000,1]` 表示文档 2 的第九页，权重 1,094,400 B，最近一次解码约 42 ms，当前可见。

模拟按字节检查容量。若命中可见请求，将其重建时间计入节省量。对未命中可见请求求和得到预估等待。这个模型不扣除 CPU 与 GPU 的重叠，不包含用户实际思考时间，也不估计驱动驻留。

| 候选 | 想解决什么 | 主要代价 |
|---|---|---|
| LRU | 最近使用的项目更可能被再次访问 | 每次命中都维护次序 |
| FIFO | 用简单顺序作为对照 | 不能区别热点和单次请求 |
| SIEVE | 在淘汰时再处理访问位 | 淘汰时可能连续扫描多项 |
| S3-FIFO | 短队列拦截一次性访问，历史队列保留键 | 多队列预算与元数据 |
| Cost | 按单位字节的重建代价和有限复用次数排序 | 大对象和旧的耗时估计可能受到不合理惩罚 |

[NSDI 2024 的 SIEVE](https://www.usenix.org/conference/nsdi24/presentation/zhang-yazhuo)和 [SOSP 2023 的 S3-FIFO](https://pdl.cmu.edu/PDL-FTP/Storage/FIFOqueues-SOSP23_abs.shtml)主要研究服务端缓存。[2026 年的对象大小研究预印本](https://arxiv.org/abs/2610.21035)进一步考察变长对象。这里实现了字节预算下的简化模拟。SIEVE 为易读性在逐出时建立键列表，模拟器本身的耗时不能当作线上算法开销。

## 复现

~~~sh
python3 -B tools/dev.py replay --budget-mib 8
python3 -B tools/dev.py check reader
python3 -B tools/dev.py replay target/lab/access.json --budget-mib 8
~~~

合成序列含 78 次请求。在 8 MiB 下，LRU 命中 24 次，SIEVE 命中 28 次，S3-FIFO 命中 32 次，成本策略命中 30 次。参见[完整输入与结果](../measurements/2026-12-31-replay.json)。这份序列有意制造顺序扫描，不能据此决定所有人的策略。

**运行时决定**　当前保留按年龄回收和专用页面预算。观察 [KOReader 的缓存成本控制](https://github.com/koreader/koreader/blob/master/frontend/document/doccache.lua)后，优先把信息显示出来。以后只有在多种访问序列中都能减少前台等待、管理开销小、关闭后能释放的方案才进入桌面候选。
