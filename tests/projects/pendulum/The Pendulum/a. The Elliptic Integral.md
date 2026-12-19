# The Elliptic Integral

The energy fixes $\dot{θ}$ at each angle, so the time to swing from the bottom to the amplitude $θ_0$ is an integral,
and four of them make the period:

$$
T = 4 \sqrt{\frac{\ell}{2 g}} \int_0^{θ_0} \frac{dθ}{\sqrt{\cos θ - \cos θ_0}}
$$

The substitution $\sin(θ / 2) = k \sin φ$, with $k = \sin(θ_0 / 2)$, turns it into the complete elliptic integral of
the first kind:

$$
T = 4 \sqrt{\frac{\ell}{g}} \, K(k)
    = 4 \sqrt{\frac{\ell}{g}} \int_0^{π / 2} \frac{dφ}{\sqrt{1 - k^2 \sin^2 φ}}
$$ {#period}

Expanding the integrand in powers of $k$ and integrating term by term gives the series of [@eq:series].
