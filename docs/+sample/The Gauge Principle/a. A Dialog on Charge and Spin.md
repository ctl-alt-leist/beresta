# A Dialog on Charge and Spin

---

**What are charge and spin in the gauge theory picture, in terms of paths, the space the paths are in, and what happens
along them?**

In both cases the path runs through space, and at each step along it the value carried turns by a small amount, in a
plane attached to the point it has reached. The two differ in which plane that is. For charge it is the internal plane
$\mathbf{f}_{12}$, none of whose directions are directions of space, and for spin it is the tangent plane
$\mathbf{t}_{12}$, whose directions are the directions of space at that point:

$$
\begin{aligned}
δ\boldsymbol{ψ} &= i \, q \, A_m \, dx^m \, \boldsymbol{ψ} \quad \text{in } \mathbf{f}_{12} \\ \\
δ\boldsymbol{ψ} &= -i \, s \, ω_m \, dx^m \, \boldsymbol{ψ} \quad \text{in } \mathbf{t}_{12}
\end{aligned}
$$

The same displacement $dx^m$ through space appears in both, and $i$ stands for a quarter turn in the plane given.

*Charge* is how far the value turns in the internal plane. Along a path the connection $A_m$ does the turning, and the
charge $q$ sets how far:

$$
\boldsymbol{ψ} \to e^{i q \int_{\mathcal{P}} dℓ^m \, A_m} \, \boldsymbol{ψ}
$$

Around a loop it comes home turned by the charge times the magnetic flux through the loop, the magnetic field $B$
crossing any surface $S$ that has the loop as its edge, added up over that surface:

$$
\begin{aligned}
κ_{\mathcal{C}} &= q \oint_{\mathcal{C}} \! dℓ^m \, A_m = q \, Φ_{\mathcal{C}} \\ \\
Φ_{\mathcal{C}} &= \int_S \! da \, B
\end{aligned}
$$

The magnetic field is the curl of the potential, so by Stokes's theorem the total over the surface equals the total
around its edge, and every surface with the same edge gives the same flux. For a loop that runs through time as well as
space the electric field enters too, and the flux is $Φ_{\mathcal{C}} = \tfrac{1}{2} \int_S da^{mn} \, F_{mn}$, the
curvature of the internal circle summed over the surface.

Double the charge and the same path turns it twice as far. A full turn of the circle is no turn at all, so charge comes
in whole-number steps:

$$
e^{2π i n} = 1 \quad \Longrightarrow \quad q = n \, e
$$

*Spin* is how far the value turns with the tangent plane. A vector lies in that plane and turns in it, and other values
turn in proportion, and what does the turning along the path is the connection of space, $ω$, fixed by its shape. On a
surface, the spin $s$ plays the part of the charge:

$$
\boldsymbol{ψ} \to e^{-i s \int_{\mathcal{P}} ω} \, \boldsymbol{ψ}
$$

Around a loop it comes home turned by the spin times the curvature of space inside, which is the flux of that curvature
through the loop, as $Φ_{\mathcal{C}}$ is the flux of $\mathbf{F}$:

$$
κ_{\mathcal{C}} = -s \oint_{\mathcal{C}} ω = s \int_S \! da \, K
$$

A scalar, with $s = 0$, never turns, a vector, with $s = 1$, turns with space, and a spinor, with $s = \tfrac{1}{2}$,
turns half as far, so it takes two full turns to come back:

$$
e^{2π i s} = \pm 1 \quad \Longrightarrow \quad s = 0, \, \tfrac{1}{2}, \, 1, \, \ldots
$$

Together, a field carried around a loop turns by both:

$$
κ_{\mathcal{C}} = q \, Φ_{\mathcal{C}} + s \int_S \! da \, K
$$

The loop is one loop, through space. Charge says how far going around it turns the value in the internal plane, and spin
how far it turns the value in the tangent plane.

---

**Written in components, does a field carry some indices for spacetime and some for the internal space, and how does
that structure differ from one spin to the next?**

A field carries one index for each group that turns it. Indices of spacetime are turned by its rotations and boosts, and
indices of the internal space by the gauge group, so that a neutral scalar $φ$ has none, the charged scalar
$\boldsymbol{ψ}$ has only its internal plane, the potential $A_m$ has one spacetime index, and a quark's field has both
kinds, a spinor index $α$ and a color index $a$:

$$
ψ_{α a} \to S_α{}^β(Λ) \, U_a{}^b(x) \, ψ_{β b}
$$

The two act independently, and the covariant derivative brings in one connection for each, the spin connection for $α$
and the gauge potential for $a$:

$$
∇_m ψ_{α a} = ∂_m ψ_{α a} + \frac{1}{4} \, ω_{mnp} \left( γ^n γ^p \right)_α{}^β ψ_{β a} - i g \, (A_m)_a{}^b ψ_{α b}
$$

The spin decides which kind of spacetime index appears. An integer spin $s$ takes $s$ vector indices, like the
coordinate differentials, so that $A_m$ has components along the directions of spacetime and $g_{mn}$ has components
along pairs of them. A half-integer spin takes a spinor index, and a spinor index is not a direction of spacetime: the
spinor space is a space of its own, turned by the double cover of the rotations at half their rate, and what ties it to
spacetime is the set of matrices $(γ^m)_α{}^β$, which carry an index of each kind and build vectors out of spinors, as
in the current $\bar{ψ} γ^m ψ$.

Without indices the field is a section of a product of bundles, $S \otimes E$ for a spinor $S$ and an internal space
$E$, one copy of each over every point. In the geometric algebra of spacetime the two kinds of index become the two
sides of an even multivector, a Lorentz rotor $L$ acting from the left and the internal phase from the right:

$$
ψ \to L \, ψ \, e^{γ_2 γ_1 q χ}
$$

---

**In both cases something generates the rotation, the gauge field for charge and spacetime itself for spin. Doesn't that
make charge and spin properties of the gauge field and of space, more than of the matter field?**

The rotation belongs to the geometry, and how strongly a field responds to it belongs to the field. Every field carried
around the same loop meets the same two rotations, one of the internal circle and one of the tangent plane, and
multiplies each by its own number:

$$
\begin{aligned}
κ_{\mathcal{C}} &= n \, α_{\mathcal{C}} + s \, β_{\mathcal{C}} \\ \\
α_{\mathcal{C}} &= e \, Φ_{\mathcal{C}} \\ \\
β_{\mathcal{C}} &= \int_S \! da \, K
\end{aligned}
$$

The angles $α_{\mathcal{C}}$ and $β_{\mathcal{C}}$ know nothing about matter, and $n$ and $s$ know nothing about the
loop. Around the same flux an electron turns once for every two turns of a Cooper pair, while a neutral field doesn't
turn at all, and no fact about the gauge field could tell the three apart.

The geometry does decide which numbers are possible. Because the internal circle closes after one turn, $n$ is a whole
number, and because the rotations of space allow a double cover, which closes after two, $s$ may be a half. The geometry
supplies the list, then, and each field is an entry on it.

---

**Spin looks like a kind of spacetime charge. Is there a short way to say that, and are the two connected, in the sense
that a certain spin would change the charge or a certain charge the spin?**

Along one path through space, charge is how far a field turns in the internal plane, and spin is how far it turns in the
plane of space's own directions. In fewer words, spin is charge under the rotations of space, and charge is spin in the
internal plane.

The two numbers are independent. A field carries both labels at once and responds to each group separately:

$$
\boldsymbol{ψ} \to e^{i n α} \, e^{i s β} \, \boldsymbol{ψ}
$$

Nature fills in the pairs freely: the electron has charge and spin $\tfrac{1}{2}$, the neutrino has spin $\tfrac{1}{2}$
and no charge, the charged pion has charge and no spin, and the $W$ has charge and spin $1$. The place where they meet
is in combination. An electric charge bound to a magnetic monopole has angular momentum stored in the field between
them, and at the smallest monopole Dirac allows, that amounts to half a unit, so that two objects with no spin make a
whole with spin $\tfrac{1}{2}$.

---

**Is there a transformation that mixes charge and spin, the way a boost mixes electric and magnetic fields?**

A boost mixes electric and magnetic fields because they are two parts of one bivector, $\mathbf{F}$, and the boost turns
one part into the other. Mixing charge and spin in the same way would need the tangent plane $\mathbf{t}_{12}$ and the
internal plane $\mathbf{f}_{12}$ to be planes of one larger space, together with a rotation of that space carrying one
into the other:

$$
\mathbf{t}_{12} \to \mathbf{f}_{12}
$$

Nothing in the theory provides it, since space has lengths and motion and the internal plane has neither, and a theorem
of Coleman and Mandula rules out such a symmetry, under broad assumptions, for interacting relativistic particles.

What does happen is that a background can lock the two rotations together. The vortex
$\boldsymbol{ψ} = f(r) \, e^{i w φ}$ of a condensate with charge number $n_c$ is changed by a rotation of space and
changed by a rotation of the circle, and left alone only when both are done at once, in proportion. What is conserved
around it is then a mixture of angular momentum $J$ and charge number $N$:

$$
J' = J - \frac{w}{n_c} \, N
$$

Around a vortex of Cooper pairs, with $w = 1$ and $n_c = 2$, an electron's angular momentum is shifted by half a unit on
account of its charge.

---

**The field has a value everywhere, including along the path. Are those values beside the point here, the picture being
about how the connection twists and what would happen to one starting value carried around the loop?**

Yes. The rotation $κ_{\mathcal{C}}$ belongs to the connection and the loop, and the value carried around is a test
value, which needs no field to be present anywhere else on the path. The field's own values enter when we compare them
with what transport would have delivered, and that comparison is the mismatch, where the energy and the current live:

$$
\oint_{\mathcal{C}} \! dℓ^m \left( ∂_m θ - q A_m \right) = 2π w_{\mathcal{C}} - κ_{\mathcal{C}}
$$

The left side is about the actual field and the right side is mostly about the connection. The field along the loop may
be arranged however it likes, yet the total by which it departs from transport is fixed up to whole turns.

---

**Spin is often introduced by saying that if we rotated the lab, the field would change. Is the meaningful statement
instead the hypothetical one, that a value carried around a loop comes back changed, with a real rotation of the lab
being a matter of dynamics?**

Mostly. Turning our axes changes the components we write down and leaves the field alone, and turning the lab over time
is dynamics. There is a third meaning, though, and it is the one that defines spin. It compares two configurations, one
being the other turned, with no process in between, and it asks what the turned one is:

$$
\boldsymbol{ψ}'(x) = e^{i s α} \, \boldsymbol{ψ}(R^{-1} x)
$$

The pattern is moved, by $R^{-1} x$, and the value at each point is turned as well, by $e^{i s α}$. Spin is the second
part. A temperature map can only be moved, while a map of the wind has to have its arrows turned too.

Transport cannot be the definition, because in flat space it does nothing around any loop and fields have spin all the
same, just as charge exists where there is no flux. The number $s$ says how a value answers to a turn, and the
connection says how much of a turn a path supplies.

---

**What is gravity in this picture, and how does spin react to it?**

Gravity is the curvature of spacetime, so it stands to spin as the electromagnetic field stands to charge. On a surface
the two connections enter the derivative side by side:

$$
∇_m \boldsymbol{ψ} = \left( ∂_m - i q A_m + i s \, ω_m \right) \boldsymbol{ψ}
$$

In spacetime $ω$ covers boosts as well as rotations, and its curvature is the Riemann tensor. A charge feels a force
from $\mathbf{F}$, and a spinning body, with spin $S^{pl}$ and velocity $u$, feels one from the curvature in the same
form:

$$
\begin{aligned}
f_m &= q \, F_{mn} \, u^n \\ \\
f_m &= -\frac{1}{2} \, S^{pl} R_{mnpl} \, u^n
\end{aligned}
$$

The parallel stops at falling. Everything falls, whatever its spin, because gravity also acts through energy and
momentum, which are the charges belonging to displacements as spin is the charge belonging to rotations. Two other
differences follow from $ω$ being built from the metric: it is not an independent field as $A_m$ is, and what sources it
is energy and momentum, where the source of $A_m$ is charge.

---

**If a spinor were an arrow in the tangent plane, a full turn of the plane would bring it back to itself. It cannot be
such an arrow, so what is it, and where does it live?**

In two dimensions a spinor is a square root of a tangent vector. Over each point of the tangent plane sit its two square
roots, and together they form a surface of two sheets joined around the origin, the surface on which $\sqrt{z}$ is
single-valued. A spinor is a point $u$ on that surface, and the tangent vector it determines is the point directly below
it:

$$
\begin{aligned}
v &= u^2 \\ \\
v \to e^{i α} v \quad &\Longrightarrow \quad u \to e^{i α / 2} u
\end{aligned}
$$

Turning the tangent plane by $2π$ carries $v$ once around the origin and carries the point above it from one sheet to
the other, so that it arrives at $-u$, above the same $v$. A second turn brings it back. The tangent plane cannot tell
the two sheets apart, and the spinor is the one bit that can, the sheet it is on. Nothing in space folds. The spinor's
value lives in a fiber of its own, distinct from the tangent plane, but attached to it by the squaring map, so that
every turn of the tangent plane fixes a turn of the spinor's fiber up to sign; it has no connection of its own and adds
no field to the theory, as the charge plane's connection $A_m$ does. What it adds is a global choice, the sheets chosen
consistently over all of space, which is the *spin structure*.

On a curved surface the same construction stands at every point. The tangent plane touches the surface there, and the
spinor's fiber stands off the tangent plane, joined to it by the squaring map, so that a spinor at $p$ determines a
tangent vector at $p$ and the tangent vector determines the spinor up to sign.

::: figure spinor-bundle.png

The fibers over one point $p$ of a curved surface. The tangent plane $T$ touches the surface at $p$ and holds the
tangent vector $v$. Standing off it along the surface's normal is the spinor's fiber $S$, the two-sheeted surface of the
square root, a space distinct from the tangent plane but joined to it: the spinor $u$, on one sheet, and $-u$, on the
other, both lie over the tip of $v$, with $v = u^2$. The same pair of fibers stands over every point of the surface.

:::{width = 0.85}
