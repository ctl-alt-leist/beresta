# Gauging the Root Surface

## The Root Surface as a Fiber

The tangent plane at a point is reached by thinking about motion, as the plane of the velocities of all the curves
through the point, and calculus on a curved space needs it before anything else, while the root surface is reached
instead through the way a rotation acts. A rotation of space acts on a vector from both sides,
$\mathbf{v} \to \mathbf{R} \, \mathbf{v} \, \tilde{\mathbf{R}}$, and on a spinor from one side only,
$\boldsymbol{ψ} \to \mathbf{R} \, \boldsymbol{ψ}$, and the one-sided action needs a space of its own to act on, on which
a full turn of space is a half turn and the rotor $\mathbf{R}(2π) = -\mathbf{1}$ is visible as a change of sign. That
space is the root surface, and having a space on which a group acts is exactly the situation in which the earlier
sections asked what follows from turning it independently at every point. This appendix asks the same question of the
root surface, treating it as though it were a gauge space like the internal plane, and finds the gauge field that local
invariance demands.

Taken by itself, without the tangent plane beneath it, the root surface is a plane, the plane of spinor values $u$, and
it is drawn as two sheets only when each value is placed over its square. In this appendix we span it by an orthonormal
pair $\mathbf{s}_1$ and $\mathbf{s}_2$, with the unit bivector $\mathbf{s}_{12} = \mathbf{s}_1 \mathbf{s}_2$ squaring to
$-1$, and write $i$ for $\mathbf{s}_{12}$, as $i$ stood for $\mathbf{f}_{12}$ in the internal plane and for
$\mathbf{t}_{12}$ in the tangent plane. A spinor value and its square are then:

$$
\begin{aligned}
\mathbf{u} &= u^1 \, \mathbf{s}_1 + u^2 \, \mathbf{s}_2 \\ \\
\mathbf{v} &= \left[ (u^1)^2 - (u^2)^2 \right] \mathbf{t}_1 + 2 \, u^1 u^2 \, \mathbf{t}_2
\end{aligned}
$$

In the complex shorthand, with $u = u^1 + i \, u^2$ and $v = v^1 + i \, v^2$, this is $v = u^2$, the squaring map of the
root surface written in two bases at once. Reading it on the basis vectors shows what it does to angles: $\mathbf{s}_1$
lands on $\mathbf{t}_1$, its opposite $-\mathbf{s}_1$ lands on $\mathbf{t}_1$ as well, $\mathbf{s}_2$ lands on
$-\mathbf{t}_1$, and the diagonal $(\mathbf{s}_1 + \mathbf{s}_2)/\sqrt{2}$ lands on $\mathbf{t}_2$, so that a right
angle in the tangent plane is half a right angle on the root surface and a straight angle on the root surface is a full
turn below it.

The three kinds of basis differ in how freely they can be chosen. The internal pair $\mathbf{f}_1, \mathbf{f}_2$ is
chosen at each point with no reference to anything else, which is what made the internal plane a gauge space, and the
tangent pair $\mathbf{t}_1, \mathbf{t}_2$ is chosen just as freely among the orthonormal pairs of a plane that space
itself supplies. The spinor pair is not free once the tangent pair is fixed, because the squaring map has the form above
only in matched bases. Turning the spinor pair by an angle $λ$ changes the components of $\mathbf{u}$ by $e^{-iλ}$, and
therefore changes the components of $u^2$ by $e^{-2iλ}$, which are the components of $\mathbf{v}$ in a tangent pair
turned by $2λ$:

$$
\begin{aligned}
u &\to e^{-iλ} \, u \\ \\
v &\to e^{-2iλ} \, v \\ \\
θ &= 2 λ
\end{aligned}
$$

Here $θ$ is the angle by which the tangent pair turns. A turn of the tangent pair by $θ$ therefore fixes the turn of the
spinor pair at $θ/2$, up to the choice between $λ$ and $λ + π$, which differ by the sign of both spinor basis vectors
and leave the tangent pair unchanged. That two-fold choice is the sheet, and making it continuously over a region is the
spin structure, so that $\mathbf{s}$ is tied to $\mathbf{t}$ at every point up to one sign, while $\mathbf{f}$ is tied
to nothing.

## Local Invariance and Its Gauge Field

Suppose for the moment that the tie is cut, so that $λ(x)$ may be chosen at every point independently of $θ(x)$, and
that the theory of a spinor field is required to be invariant under that choice, exactly as the theory of the charged
field was required to be invariant under the choice of $\mathbf{f}_1, \mathbf{f}_2$. The derivative of the components,
$∂_m u$, compares components read against spinor pairs at two neighboring points and so depends on how those pairs were
chosen, and the cure is the same as before, a rule of transport that says which point of the neighboring root surface
counts as the same value, $δu = -i \, Ω_m \, dx^m \, u$, with a new connection $Ω_m$. The covariant derivative and the
transformation that keeps it covariant are then:

$$
\begin{aligned}
∇_m u &= ∂_m u + i \, Ω_m \, u \\ \\
Ω_m &\to Ω_m + ∂_m λ
\end{aligned}
$$

Under $u \to e^{-iλ} u$ the derivative of the components acquires the term $-i \, ∂_m λ \, u$, and the shift of $Ω_m$
cancels it, so that $∇_m u \to e^{-iλ} \, ∇_m u$ and every quantity built from $u^* u$ and $∇_m u$ is invariant. The
field strength and the loop rotation follow as they did for the potential:

$$
\begin{aligned}
G_{mn} &= ∂_m Ω_n - ∂_n Ω_m \\ \\
κ_{\mathcal{C}} &= \oint_{\mathcal{C}} \! dℓ^m \, Ω_m = \frac{1}{2} \int_S \! da^{mn} \, G_{mn}
\end{aligned}
$$

Nothing in this construction differs from the one that produced electromagnetism. The connection $Ω_m$ is a one-form, so
its quanta would be spin one, and with a Maxwell term of its own it would satisfy Maxwell's equations with the spinor
field's current as their source:

$$
\mathcal{L} = \left| ∇_m u \right|^2 - V\!\left( u^* u \right) - \frac{1}{4} \, G_{mn} G^{mn}
$$

The theory is consistent as it stands, and it is a theory of a second photon coupled to a new charge that spinor fields
carry and vector fields do not. The defect shows when we compare it with the tangent plane. A tangent vector field such
as the gradient of a scalar is carried by the connection of space, $∇_m v = ∂_m v + i \, ω_m \, v$, the rule written in
the complex shorthand with $s = 1$, while the vector $u^2$ built from a spinor field is carried by whatever carries $u$,
and the two rules agree only if squaring commutes with transport. The difference is a single term:

$$
∇_m \left( u^2 \right) - 2 \, u \, ∇_m u = i \left( ω_m - 2 \, Ω_m \right) u^2
$$

With $Ω_m$ free, the square of a spinor is carried differently from every other arrow in the same tangent plane, so that
two arrows that agree at one point disagree after being carried around a circuit, and the squaring map, which was the
whole content of the statement that the spinor is a square root of a tangent vector, fails to survive transport. What
local invariance produced in the untied theory is therefore an internal charge that only spinors carry, with no
connection to the rotations of space beyond its label, and it becomes spin only when the tie is restored.

## The Tie Fixes the Field

Restoring the tie means requiring the squaring map to hold in every pair of matched bases and to be carried by
transport, and the term displayed above then forces the connection:

$$
\begin{aligned}
Ω_m &= \frac{1}{2} \, ω_m \\ \\
λ &= \frac{1}{2} \, θ
\end{aligned}
$$

The two transformation laws now agree with one another, since a turn of the tangent pair by $θ$ shifts $ω_m$ by $∂_m θ$
and therefore shifts $Ω_m$ by $∂_m λ$, so that the two gauge freedoms of the untied theory have become one, the choice
of a tangent pair, with the spinor pair following it at half the angle. The connection of space is itself built from the
tangent pair: carrying $\mathbf{t}_1$ a step $dx^m$ and keeping only the part of its change that lies in the tangent
plane turns it toward $\mathbf{t}_2$ at the rate $ω_m = \mathbf{t}_2 \cdot ∂_m \mathbf{t}_1$, which is how the
derivative of $v = v^1 + i \, v^2$ acquires the term $i \, ω_m \, v$, and Gauss's theorema egregium makes its curl the
Gaussian curvature. The field strength of the root surface is therefore half of it:

$$
\begin{aligned}
∂_1 ω_2 - ∂_2 ω_1 &= K \sqrt{g} \\ \\
G_{12} &= \frac{1}{2} \, K \sqrt{g}
\end{aligned}
$$

The gauge field that local invariance on the root surface demands is the connection of space at half strength, and its
loop rotation is half the curvature enclosed, which is the $s = \tfrac{1}{2}$ entry of the loop total met earlier. It is
not a new field, since the tangent pairs, and with them $ω_m$, are fixed by the metric, and so the root surface adds no
local degree of freedom at all, only the sign that the spin structure joins from point to point.

The Maxwell term of the untied theory has a meaning in the tied one. In an orthonormal pair
$G_{mn} G^{mn} = 2 \, G_{12}^2 = \tfrac{1}{2} K^2$, so that the term becomes $-\tfrac{1}{8} K^2$, a Lagrangian for the
metric quadratic in the curvature. On a surface this is the simplest local dynamics the metric can have, since the
integral of $K$ itself over a closed surface is fixed by its topology, $2πχ$ by the Gauss–Bonnet theorem, and so the
Einstein–Hilbert action has no local content in two dimensions, while the square of the curvature does. Giving the root
surface's gauge field its own Maxwell term is in this sense a theory of gravity on the surface, quadratic in the
curvature, rather than a theory of a new force.

Loosening the tie only partly leaves something real behind. If the squaring map is kept but the connection on the root
surface is allowed to differ from half the connection of space, the difference $a_m = Ω_m - \tfrac{1}{2} ω_m$ shifts by
nothing under the tied transformations, $λ = θ/2$, and is an ordinary one-form, a field that spinors feel and vectors do
not. In four dimensions this difference is the contorsion of the connection, the part of it built from the torsion, and
the theory that admits it is the one taken up below.

## Four Dimensions

In spacetime the root surface is replaced by the space of even multivectors on which a rotor acts from the left, the
Dirac spinor written $\boldsymbol{ψ} = ρ^{1/2} e^{Iβ/2} \mathbf{R}$ earlier, and the connection is a bivector-valued
one-form, $ω_m = \tfrac{1}{2} \, ω_m{}^{np} \, \mathbf{t}_{np}$, six components for each direction $m$. The two ways a
rotor acts become two ways the same connection enters a derivative, read in a frame field, once from the left at half
weight for a spinor and once as a commutator for a vector:

$$
\begin{aligned}
∇_m \boldsymbol{ψ} &= ∂_m \boldsymbol{ψ} + \frac{1}{2} \, ω_m \, \boldsymbol{ψ} \\ \\
∇_m \mathbf{v} &= ∂_m \mathbf{v} + \frac{1}{2} \left( ω_m \, \mathbf{v} - \mathbf{v} \, ω_m \right)
\end{aligned}
$$

The first of these is the component form $\tfrac{1}{4} ω_{mnp} γ^n γ^p$ written earlier, and in two dimensions, where
$ω_m = ω_m \, \mathbf{t}_{12}$, it is $∂_m u + \tfrac{i}{2} ω_m u$, the tied connection found above. Under a rotor that
varies from point to point the connection must shift by the derivative of the rotor, and the curvature acquires a
commutator:

$$
\begin{aligned}
\boldsymbol{ψ} &\to \mathbf{R} \, \boldsymbol{ψ} \\ \\
ω_m &\to \mathbf{R} \, ω_m \, \tilde{\mathbf{R}} - 2 \left( ∂_m \mathbf{R} \right) \tilde{\mathbf{R}} \\ \\
\mathcal{R}_{mn} &= ∂_m ω_n - ∂_n ω_m + \frac{1}{2} \left[ ω_m, ω_n \right]
\end{aligned}
$$

The commutator follows from $[∇_m, ∇_n] \, \boldsymbol{ψ} = \tfrac{1}{2} \mathcal{R}_{mn} \, \boldsymbol{ψ}$, and the
same transformation law makes the vector derivative covariant, as substituting
$\mathbf{v} \to \mathbf{R} \, \mathbf{v} \, \tilde{\mathbf{R}}$ confirms once
$\tilde{\mathbf{R}} \, ∂_m \mathbf{R} = -∂_m \tilde{\mathbf{R}} \, \mathbf{R}$ is used. The curvature $\mathcal{R}_{mn}$
is the Riemann tensor written as a bivector for each pair of directions, and its commutator term is absent on a surface,
where the rotations commute, and present in spacetime, where they do not, so that in four dimensions the connection of
the spinor's fiber is turned by itself, as the gluon field is.

The tie survives in the same form. The rotor of a spinor carries a reference frame to the frame
$\mathbf{t}_m = \mathbf{R} \, γ_m \, \tilde{\mathbf{R}}$, the four-dimensional squaring map, and requiring it to be
carried by transport forces the spinor's connection to be the one that carries vectors, entering once from the left at
half weight. Space then supplies a second tie, the *tetrad* $e^m{}_m$, which identifies each frame direction
$\mathbf{t}_m$ with a combination of the coordinate directions and so solders the tangent space to spacetime itself, and
with the tetrad comes the torsion, the failure of the frame's directions to close into small parallelograms:

$$
T^m{}_{μν} = ∂_μ e^m{}_ν - ∂_ν e^m{}_μ + ω_μ{}^m{}_n \, e^n{}_ν - ω_ν{}^m{}_n \, e^n{}_μ
$$

Setting the torsion to zero fixes all twenty-four components of $ω_m{}^{np}$ in terms of the sixteen of $e^m{}_μ$, and
the local rotations and boosts, six at each point, remove six of the sixteen, leaving ten, the components of the metric
$g_{μν} = η_{mn} \, e^m{}_μ \, e^n{}_ν$. The independent field of the tied theory is therefore the tetrad, with one
index of each kind, and of its components only the symmetric combination survives the local rotations, so that its
fluctuations about flat space are a symmetric tensor $h_{mn}$, whose traceless part is spin two. The quantum of the
gauge theory of the spinor's fiber is in this way the graviton rather than a spin-one particle: the connection has one
form index, as every connection does, but it is not the independent field, and the field it is built from carries two.

Gauging the root surface as fully as the tie allows, keeping the tetrad and the squaring map while letting $ω_m{}^{np}$
vary as a field of its own, is the theory set up by Kibble in 1961 and by Sciama, in which the local rotations and
translations of spacetime are gauged together, and with the Einstein–Hilbert action it is the Einstein–Cartan theory.
Varying the connection independently gives an equation with no derivatives of the torsion, which sets the torsion at
each point proportional to the density of spin of the matter there and to Newton's constant, so that it vanishes
wherever there is no spinning matter and never propagates. Eliminating it leaves the Einstein equations together with a
contact interaction between spin densities, far too weak to see at any density yet reached. Even treated as fully as a
gauge field can be, the connection of the spinor's fiber adds no field that travels, and its one new piece of content,
the torsion, is confined to where the spinors are, which is the four-dimensional counterpart of the one-form $a_m$ left
over on the surface.
