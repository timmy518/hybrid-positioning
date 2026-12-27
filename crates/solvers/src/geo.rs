use crate::Error;

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const E2: f64 = F * (2.0 - F);

/// WGS84 geodetic coordinates. Height is above the ellipsoid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geodetic {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub ellipsoid_m: f64,
}

/// Earth-centred, Earth-fixed coordinates in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ecef {
    pub x_m: f64,
    pub y_m: f64,
    pub z_m: f64,
}

/// Cartesian coordinates relative to a surveyed tangent frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enu {
    pub east_m: f64,
    pub north_m: f64,
    pub up_m: f64,
}

// Matrix products and projection at Earth scale can cross an inclusive
// boundary by a few nanometres. Only snap computed values, never input.
pub(crate) fn snap_boundary(x: f64, min: f64, max: f64) -> f64 {
    let bounded = x.clamp(min, max);
    if (x - bounded).abs() <= 1e-6 {
        bounded
    } else {
        x
    }
}

fn radius(sin_lat: f64) -> f64 {
    A / (1.0 - E2 * sin_lat * sin_lat).sqrt()
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Geodetic {
    fn validate(self) -> Result<(), Error> {
        if !(-90.0..=90.0).contains(&self.latitude_deg)
            || !(-180.0..=180.0).contains(&self.longitude_deg)
            || !(-100_000.0..=100_000_000.0).contains(&self.ellipsoid_m)
        {
            return Err(Error::InvalidCoordinate);
        }
        Ok(())
    }

    /// Subtract the geoid undulation at this position, in metres.
    pub fn msl_m(self, geoid_m: f64) -> Result<f64, Error> {
        self.validate()?;
        if !(-200.0..=200.0).contains(&geoid_m) {
            return Err(Error::InvalidGeoid);
        }
        Ok(self.ellipsoid_m - geoid_m)
    }

    /// Unit east, north and up axes expressed in ECEF.
    pub(crate) fn axes(self) -> [[f64; 3]; 3] {
        let (s, c) = self.latitude_deg.to_radians().sin_cos();
        let (sl, cl) = self.longitude_deg.to_radians().sin_cos();
        [[-sl, cl, 0.0], [-s * cl, -s * sl, c], [c * cl, c * sl, s]]
    }

    pub fn to_ecef(self) -> Result<Ecef, Error> {
        self.validate()?;
        let [x, y, z] = self.axes()[2];
        let n = radius(z);
        Ok(Ecef {
            x_m: (n + self.ellipsoid_m) * x,
            y_m: (n + self.ellipsoid_m) * y,
            z_m: (n * (1.0 - E2) + self.ellipsoid_m) * z,
        })
    }
}

impl Ecef {
    pub(crate) fn xyz(self) -> [f64; 3] {
        [self.x_m, self.y_m, self.z_m]
    }

    /// Invert the ellipsoid normal. The exact polar axis uses longitude zero.
    pub fn to_geodetic(self) -> Result<Geodetic, Error> {
        let p = self.x_m.hypot(self.y_m);
        if !(6_000_000.0..=110_000_000.0).contains(&p.hypot(self.z_m)) {
            return Err(Error::InvalidCoordinate);
        }
        let mut lat = self.z_m.atan2(p);
        for _ in 0..10 {
            let s = lat.sin();
            lat = (self.z_m + E2 * radius(s) * s).atan2(p);
        }
        // Projection onto the normal avoids division by cos(latitude) near a pole.
        let (s, c) = lat.sin_cos();
        let point = Geodetic {
            latitude_deg: lat.to_degrees(),
            longitude_deg: if p == 0.0 {
                0.0
            } else {
                self.y_m.atan2(self.x_m).to_degrees()
            },
            ellipsoid_m: snap_boundary(
                p * c + self.z_m * s - A * (1.0 - E2 * s * s).sqrt(),
                -100_000.0,
                100_000_000.0,
            ),
        };
        point.validate()?;
        Ok(point)
    }

    pub fn to_enu(self, origin: Geodetic) -> Result<Enu, Error> {
        let base = origin.to_ecef()?.xyz();
        let point = self.xyz();
        let delta = std::array::from_fn(|i| point[i] - base[i]);
        Enu::from_solution(origin.axes().map(|axis| dot(axis, delta)))
    }
}

impl Enu {
    pub(crate) fn from_solution(xyz: [f64; 3]) -> Result<Self, Error> {
        let [east_m, north_m, up_m] = xyz.map(|v| snap_boundary(v, -100_000.0, 100_000.0));
        let local = Self {
            east_m,
            north_m,
            up_m,
        };
        local.validate()?;
        Ok(local)
    }

    pub(crate) fn xyz(self) -> [f64; 3] {
        [self.east_m, self.north_m, self.up_m]
    }

    pub(crate) fn validate(self) -> Result<(), Error> {
        if self
            .xyz()
            .iter()
            .any(|v| !(-100_000.0..=100_000.0).contains(v))
        {
            return Err(Error::InvalidCoordinate);
        }
        Ok(())
    }

    pub fn to_ecef(self, origin: Geodetic) -> Result<Ecef, Error> {
        self.validate()?;
        let base = origin.to_ecef()?.xyz();
        let [e, n, u] = origin.axes();
        let coord = |i: usize| base[i] + dot(self.xyz(), [e[i], n[i], u[i]]);
        Ok(Ecef {
            x_m: coord(0),
            y_m: coord(1),
            z_m: coord(2),
        })
    }
}
