# Gradient descent

梯度下降通过反复更新参数来减小损失。每一步沿着 **负梯度方向** 前进，步长由学习率 $\eta$ 控制。

$$
\theta_{t+1}=\theta_t-\eta\,\nabla_{\theta}\mathcal{L}(\theta_t)
$$

## 从公式到代码

在 [训练循环](train.py#L6) 中，每次迭代都记录更新前的损失。改变 `learning_rate` 后，对比不同步长需要的迭代次数。

```python
def step(theta, gradient, learning_rate):
    return theta - learning_rate * gradient
```

> 固定初始参数和输入数据，才能比较学习率对收敛速度的影响。

## 实验记录

| 参数 | 起点 | 步长 | 迭代次数 |
| --- | --- | --- | --- |
| Baseline | 5.0 | 0.05 | 40 |
| Control | 5.0 | 0.10 | 40 |

### 下一轮

- [x] 对比两个固定步长
- [ ] 绘制损失随训练步数的变化曲线
