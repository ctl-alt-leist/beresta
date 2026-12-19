# A Gallery of Notation

This appendix sets a little of everything the typesetter must handle, so that a test can build it and find every command
known.

## Vectors and Operators

The position of the bob is $\mathbf{r} = \ell (\sin θ \, \hat{\mathbf{x}} - \cos θ \, \hat{\mathbf{y}})$, its angular
momentum $\mathbf{L} = \mathbf{r} \times m \dot{\mathbf{r}}$, and in the quantum pendulum the Hamiltonian is an operator
whose expectation in a state $\ket{ψ}$ is $\braket{ψ | \hat{H} | ψ}$.

$$
\hat{H} = -\frac{\hbar^2}{2 m \ell^2} \frac{∂^2}{∂ θ^2} + m g \ell (1 - \cos θ)
$$

## Aligned Relations

$$
\begin{aligned}
    E &= T + V \\ \\
    T &= \frac{1}{2} m \ell^2 \dot{θ}^2 \\ \\
    V &= m g \ell (1 - \cos θ)
\end{aligned}
$$

## Matrices and Cases

Linearized about either equilibrium, the motion is governed by a matrix:

$$
\frac{d}{dt} \begin{pmatrix} θ \\ \dot{θ} \end{pmatrix}
    = \begin{pmatrix} 0 & 1 \\ \mp ω_0^2 & 0 \end{pmatrix}
    \begin{pmatrix} θ \\ \dot{θ} \end{pmatrix}
$$

and the two equilibria differ in kind:

$$
λ = \begin{cases}
    \pm i ω_0 & \text{at the bottom} \\
    \pm ω_0 & \text{at the top}
\end{cases}
$$

## Sums, Products, and Limits

$$
\frac{2}{π} K(k) = \sum_{n = 0}^{\infty}
    \left( \frac{(2 n)!}{2^{2 n} (n!)^2} \right)^2 k^{2 n}
$$

Euler's product for the sine, whose small-angle limit the harmonic approximation keeps, and that limit itself:

$$
\begin{aligned}
    \sin θ &= θ \prod_{n = 1}^{\infty}
        \left( 1 - \frac{θ^2}{n^2 π^2} \right) \\ \\
    \lim_{θ_0 \to 0} \frac{T}{T_0} &= 1
\end{aligned}
$$

The logarithm appears near the separatrix, where $T \approx \frac{4}{ω_0} \log \frac{4}{\sqrt{1 - k^2}}$, and the
fonts include the calligraphic $\mathcal{L}$, the blackboard $\mathbb{R}$, and the Fraktur $\mathfrak{so}(2)$.
