"""Plot the position of each leaf as a point on a spiral."""

from math import cos, pi, sin, sqrt

PHI = (1 + sqrt(5)) / 2
GOLDEN_ANGLE = 2 * pi / PHI**2


def spiral(n):
    """One point per leaf, from the center out."""
    for i in range(n):
        radius = sqrt(i + 0.5)
        theta = i * GOLDEN_ANGLE
        yield radius * cos(theta), radius * sin(theta)


if __name__ == "__main__":
    print(f"The golden angle   {GOLDEN_ANGLE * 180 / pi:.3f}°")
    for i, (x, y) in enumerate(spiral(5), start=1):
        print(f"Leaf {i:02}     x = {x:7.3f}     y = {y:7.3f}")
