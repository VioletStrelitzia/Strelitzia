# The golden angle

Plants grow one leaf at a time. How can a new leaf avoid sitting directly above an older one?

## A turn between leaves

Try turning the stem by the **golden angle** at every step. If the golden ratio is $\varphi$, the turn is

$$
\alpha = \frac{360^\circ}{\varphi^2} \approx 137.508^\circ
$$

In this simple model, each point moves a little further from the centre. Open the [spiral generator](spiral.py#L9) to see how it works.

## Three experiments

| Turn | Pattern | Points |
| --- | --- | ---: |
| 90° | Four spokes | 240 |
| 120° | Three spokes | 240 |
| 137.508° | A spiral | 240 |

> What happens when the number of points doubles?

- [x] Compare the three angles
- [ ] Draw the next 240 points
