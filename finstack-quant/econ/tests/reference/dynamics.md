# Linear policy dynamics and shock recovery

The [dated study](../structural/dynamics.rs) uses a scalar autoregression
with persistence 0.8 and unit innovation loading 0.3. A one-unit impulse
decays geometrically. The unconditional variance is 0.09 / (1 − 0.64) = 0.25.
The first three forecast error variances are 0.09, 0.1476 and 0.184464.
With initial level one, the unshocked path is 0.8, 0.64, 0.512. Adding the
impulse gives 1.1, 0.88 and 0.704 and the next three expected levels are
0.5632, 0.45056 and 0.360448. At persistence one the finite responses remain
defined and the stationary covariance is absent.

The [observation checks](../structural/recovery.rs) follow
[Fernández-Villaverde et al.](https://www.nber.org/papers/w12349).
State and innovation coordinates use the same timing in both equations.
For a previous state s and innovation e, the next state is As + Be
and the current measurement is Cs + De. For first differences, subtract
the measurement selector from C. Measurement noise is independent and
enters after this transformation. A unit-circle zero from differencing
prevents a strictly stable inverse. It need not imply a positive limiting
prediction variance for the state itself.

The scalar nonfundamental example is x(t) = e(t) + 2 e(t−1).
The transmission zero is −2. The invertible representation has shock
standard deviation 2 and lag coefficient 0.5. The successive orthogonal
news coefficients of the original shock are 0.5, 0.75 and −0.375.
Their cumulative squared loadings give 0.25, 0.8125 and 0.953125.
The population VAR(1) coefficient is 2/5. Observing the shock itself
gives complete recovery, but the joint lag covariance becomes singular.
An absent projection reports this identification issue. The tests allow
absolute error 1e−10 for numerical rank, Riccati and projection calculations
and 1e−11 for scalar propagation.

With independent measurement variance one on x and an exact observation
of news, the current shock remains directly observed. The three cumulative
shares remain one. Moving the noise to news leaves only x observed exactly
and restores the unstable zero of the noiseless subsystem. Reported
transmission zeros still describe the full signal transfer before noise.
