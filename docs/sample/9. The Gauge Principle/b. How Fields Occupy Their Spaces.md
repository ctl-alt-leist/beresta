# How Fields Occupy Their Spaces

## Two Factors at Every Point

A field's value at a point lies in a product of two spaces, one turned by the rotations and boosts of space and one turned by a group attached to space, and its spin and its charge are the labels of those two factors. The electron's value is a spinor with a charge, an element of $S \otimes E$ with $S$ the spinor's fiber and $E$ the internal plane, the photon's value is a rule that takes a direction to an infinitesimal turn of the internal plane, and a quark's value is a spinor with a color, an element of $S \otimes \mathbb{C}^3$. Every entry in the tables below is a statement of this kind, giving which space each factor is, how many real numbers a value holds at one point of spacetime, and which connection turns it, and nothing is said here about which of these fields nature uses together or how a symmetry is hidden, only about how the spaces can be occupied.

## The Spaces

Five spaces do all the work, two that belong to space itself and three that are attached to it:

| Space | Basis | Where it comes from | Group acting | Connection | Independent field |
| --- | --- | --- | --- | --- | --- |
| tangent space $T$ | $\mathbf{t}_a$ | the velocities of curves through the point | rotations and boosts | $ω_m$ | no, fixed by the metric |
| spinor fiber $S$ | $\mathbf{s}_1, \mathbf{s}_2$ on a surface | the square root of $T$, joined by a spin structure | rotors, the double cover | $\tfrac{1}{2} ω_m$, from one side | no, fixed by the metric |
| internal plane | $\mathbf{f}_1, \mathbf{f}_2$ | attached | $U(1)$ | $A_m$, one generator | yes |
| internal $\mathbb{C}^2$ | two complex directions | attached | $SU(2)$ | $A_m$, three generators | yes |
| internal $\mathbb{C}^3$ | three complex directions | attached | $SU(3)$ | $A_m$, eight generators | yes |

The first two rows are soldered to space, the tangent space because it is made from space's curves and the spinor fiber because it is the square root of the tangent space, as the next appendix works out, where its basis $\mathbf{s}_1, \mathbf{s}_2$ is introduced, so that their connection is the connection of space and brings no field of its own. The last three are attached without being made from anything, and each brings an independent connection. One more space appears in every gauge field, the space $T^*$ of linear rules that take a direction to a number, the dual of the tangent space, in which the differential $dx^m$ and every one-form live, and a field that carries one index $μ$ downstairs has a factor of $T^*$.

## One-Sided and Two-Sided

Each group acts in two basic ways, and the distinction settles which gauge fields are charged. It acts from one side on the smallest space it turns, a matrix multiplying a column or a rotor multiplying a spinor, and it acts from both sides on its own infinitesimal turns, its generators, by conjugation, $X \to U X U^{-1}$ or $X \to \mathbf{R} \, X \, \tilde{\mathbf{R}}$, which is the *adjoint* action. Changing the reference at a point conjugates the turns read against it, and the value of a connection is a turn, a generator of the group, so the internal factor of every gauge field is the adjoint:

| Group | One-sided space | Two-sided space, the adjoint | Dimension of the adjoint | Turns commute | The connection is |
| --- | --- | --- | --- | --- | --- |
| $U(1)$ | internal plane, charge $q$ | one generator, left unchanged | 1 | yes | neutral, the photon |
| $SU(2)$ | $\mathbb{C}^2$, the doublet | $\mathbb{R}^3$, the triplet | 3 | no | charged, the $W$ fields |
| $SU(3)$ | $\mathbb{C}^3$, the triplet | traceless Hermitian $3 \times 3$ matrices, the octet | 8 | no | colored, the gluons |
| rotations of a surface | spinor fiber, $s = \tfrac{1}{2}$ | the bivector $\mathbf{t}_{12}$, left unchanged | 1 | yes | neutral |
| rotations and boosts of spacetime | Dirac spinors | bivectors | 6 | no | turned by itself |

Whether a gauge field is charged is decided in the fifth column. For $U(1)$ all turns commute, so $e^{iχ} X e^{-iχ} = X$ for every generator $X$, the adjoint is trivial, and the photon is unchanged by any change of reference in the internal plane, which is why it carries no charge although it is the field that charge responds to. For $SU(2)$ and $SU(3)$ the turns fail to commute, conjugation moves the generators among themselves, and the gauge field is turned by the very group whose connection it is, which is the commutator in the field strength met in the non-abelian section. The same split runs through the spacetime rows, where the rotations of a surface commute and its connection is neutral, while the rotations and boosts of spacetime do not commute and its connection appears inside its own curvature.

The row for $SU(2)$ repeats the relation between a spinor and a vector. The group $SU(2)$ is the group of rotors of three-dimensional space, its doublet is a spinor of that space, and its triplet is the space of vectors there, the sphere of directions drawn at each corner of the non-abelian plaquette, built from the doublet as a vector is built from a spinor:

$$
n^a = \boldsymbol{ψ}^\dagger σ^a \boldsymbol{ψ}
$$

Here $σ^a$ are the Pauli matrices, and this is the counterpart in the internal space of $v = u^2$ and of the current $\bar{ψ} γ^m ψ$, so that the doublet is the root of the sphere in the same sense that the spinor fiber is the root of the tangent plane, a full turn of the sphere reversing the sign of the doublet. The octet of $SU(3)$ is not a square of the triplet in this way, and it sits instead inside the product of the triplet with its conjugate, $3 \otimes \bar{3} = 8 \oplus 1$, which is why a gluon is described as carrying a color and an anticolor.

## Matter

Matter fields have no form index, and their spin factor is either trivial or the spinor fiber, combined with any of the internal spaces:

| Field | Spin factor | Internal factor | Real components | Example |
| --- | --- | --- | --- | --- |
| neutral scalar | trivial, $s = 0$ | trivial | 1 | a real scalar field |
| charged scalar | trivial, $s = 0$ | internal plane, charge $q$ | 2 | the field $\boldsymbol{ψ}$ of this chapter, a Cooper pair with $n = 2$ |
| scalar doublet | trivial, $s = 0$ | $\mathbb{C}^2$ | 4 | the Higgs field |
| scalar triplet | trivial, $s = 0$ | $\mathbb{C}^3$ | 6 | none known among elementary fields |
| neutral spinor | $S$, $s = \tfrac{1}{2}$ | trivial | 8 | a neutrino with no weak charge, if one exists |
| charged spinor | $S$, $s = \tfrac{1}{2}$ | internal plane, charge $q$ | 8 | the electron, in electromagnetism alone |
| spinor doublet | $S$, $s = \tfrac{1}{2}$ | $\mathbb{C}^2$ | 16 | a pair turned into each other, such as the electron and its neutrino |
| spinor triplet | $S$, $s = \tfrac{1}{2}$ | $\mathbb{C}^3$ | 24 | a quark of one flavor in its three colors |

The counts are for a Dirac spinor in four dimensions, four complex components, and two entries need a word. A charge adds no components to a spinor, since a Dirac spinor is already complex and the $U(1)$ phase acts on its existing complex structure, from the right in the rotor form $\boldsymbol{ψ} \to \mathbf{L} \, \boldsymbol{ψ} \, e^{γ_2 γ_1 q χ}$, while a scalar must become complex to carry a charge at all, which doubles its single component. The doublet of spinors in nature involves only one handedness of each spinor, which halves its count, a refinement that belongs with the symmetry breaking set aside here.

## Gauge Fields and Gravity

Every gauge field has one factor of $T^*$, for the direction along which it compares fibers, and one adjoint factor, for the turn it returns, so that it is a section of $T^* \otimes \mathfrak{g}$, with $\mathfrak{g}$ the space of generators. The fields of gravity follow the same pattern with the rotations and boosts of spacetime in place of the internal group:

| Field | First factor | Second factor | Components per point | Spin of the quanta | Turned by its own group |
| --- | --- | --- | --- | --- | --- |
| photon $A_m$ | $T^*$ | $\mathfrak{u}(1)$, one generator | 4 | 1 | no |
| $W$ fields $A^r{}_m$ | $T^*$ | $\mathfrak{su}(2)$, three generators | 12 | 1 | yes |
| gluons $A^r{}_m$ | $T^*$ | $\mathfrak{su}(3)$, eight generators | 32 | 1 | yes |
| spin connection $ω_m{}^{np}$ | $T^*$ | bivectors, six | 24 | none of its own, fixed by $e^m{}_μ$ | yes |
| tetrad $e^m{}_μ$ | $T^*$ | $T$ | 16 | the graviton, through $h_{mn}$ | not applicable |
| metric perturbation $h_{mn}$ | $T^*$ | $T^*$, symmetric | 10 | 2, its traceless part | not applicable |

A gauge field therefore lives in neither the tangent space nor the internal space alone but in their product, as a linear rule from a direction to a turn, and the photon only appears to live in $T^*$ by itself because its second factor has one dimension and is left unchanged by every change of reference. The counts are before the gauge freedom and the constraints are removed, after which a massless field of spin one keeps two polarizations, as does the graviton. The spin connection stands in the table exactly where a gauge field stands, one form index and one adjoint index, and the difference lies in the soldering: the tetrad ties the tangent space to spacetime, the connection is then fixed by it, and the independent field is the tetrad, whose symmetric part is $h_{mn}$, which is why the quanta of the gravitational connection have spin two rather than one.

## Reading a Covariant Derivative

The tables combine into one working rule, that the covariant derivative of a field adds one connection term for each index it carries, the connection of that index's space acting in that index's way. The rule reproduces every case:

| Field | Indices | Terms of $∇_m$ beyond $∂_m$ |
| --- | --- | --- |
| neutral scalar $φ$ | none | none |
| charged scalar $\boldsymbol{ψ}$ | internal | $-i q A_m \boldsymbol{ψ}$ |
| electron $ψ_α$ | spinor and charge | $\tfrac{1}{4} ω_{mnp} (γ^n γ^p)_α{}^β ψ_β$ and $-i q A_m ψ_α$ |
| quark $(ψ_α)_a$ | spinor and color | $\tfrac{1}{4} ω_{mnp} (γ^n γ^p)_α{}^β (ψ_β)_a$ and $-i g (A_m)_a{}^b (ψ_α)_b$ |
| photon $A_n$ | one form index | $-ω_m{}^p{}_n A_p$ |
| gluon $A^r{}_n$ | form index and adjoint | $-ω_m{}^p{}_n A^r{}_p$ and $g f^{rst} A^s{}_m A^t{}_n$ |
| metric perturbation $h_{nl}$ | two form indices | $-ω_m{}^p{}_n h_{pl}$ and $-ω_m{}^p{}_l h_{np}$ |

Here $ω_m{}^p{}_n$ is the connection of spacetime written on the frame and $f^{rst}$ are the structure constants of $SU(3)$, the numbers in $[T_r, T_s] = i f^{rst} T_t$ that record how its turns fail to commute. The photon's derivative has no term in $A_m$, because its internal factor is trivial, and the gluon's has one, because its internal factor is the octet on which $SU(3)$ acts, and that term is the whole of what it means for a gauge field to be charged. Spin is read in the same way from the spacetime indices, none for $s = 0$, a spinor index for $s = \tfrac{1}{2}$, one form index for $s = 1$, and a symmetric pair for $s = 2$, each turned by the connection of space in its own way, from one side at half weight for the spinor and from both sides at full weight for every index that is a direction.
