# Violet 工作区

## 文件访问

```mermaid
flowchart LR
    A(编辑器) --> B[Workspace]
    B --> C{文件位置}
    C -->|本机| D[(Local)]
    C -->|远程| E[(SFTP)]
```

## 远程保存

```mermaid
sequenceDiagram
    participant E as 编辑器
    participant W as Workspace
    participant S as SFTP
    E->>W: 保存当前版本
    W->>S: 核对文件指纹
    S-->>W: 版本一致
    W->>S: 写入临时文件并替换
    S-->>W: 完成
    W-->>E: 更新保存状态
```

## 示例时间分配

```mermaid
pie showData
    "文档阅读" : 46
    "编辑" : 32
    "代码审阅" : 15
    "搜索" : 7
```
