"""A quadratic loss with its minimum at theta = 2."""


def train(theta, learning_rate, steps):
    for iteration in range(steps):
        loss = (theta - 2) ** 2
        gradient = 2 * (theta - 2)
        yield iteration, theta, loss
        theta -= learning_rate * gradient


if __name__ == "__main__":
    for rate in (0.05, 0.10):
        print(rate, list(train(5, rate, 40))[-1])
