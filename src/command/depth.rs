//! Pick order along the eye ray (GUI-free): what lies nearest the eye under the cursor is
//! what a pick lights and takes; things behind it are reached only on purpose, through
//! Select Other (a still hover, or the arrow keys).
//!
//! An edge or a vertex is "in front" when no face of another surface lies before it on
//! the ray. The face the edge bounds does not hide it: under the cursor a few pixels off
//! the edge, that face is hit in front of the edge at a grazing view. Every other face
//! hides it once it lies more than `slack` before it (a hair: the size of a pixel or two at
//! that depth). A margin proportional to the distance (2 % of it, once) let the edges of a
//! plate behind the one under the cursor win over its face.

/// The nearest face the eye ray hits under the cursor, as an edge test sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontHit {
    /// Distance along the (unit) ray.
    pub t: f64,
    /// The face is one of the edge's own faces (same component, same name).
    pub bounds: bool,
}

/// Whether an edge point at distance `t_edge` along the ray shows past `front`.
pub fn shows_past(t_edge: f64, front: Option<FrontHit>, slack: f64) -> bool {
    match front {
        None => true,
        Some(h) if h.bounds => true,
        Some(h) => t_edge <= h.t + slack.max(0.0),
    }
}

/// The slack of [`shows_past`]: `px` pixels at that depth (`world_per_px`, mm a pixel), and
/// at least a thousandth of the edge's size (10 mm at least), so numeric noise on a face
/// flush with the edge does not hide it.
pub fn slack(world_per_px: f64, px: f64, edge_size: f64) -> f64 {
    (world_per_px.abs() * px).max(1e-3 * edge_size.max(10.0))
}

/// Hits along the ray in depth order, each key once (its nearest hit): a face meshed in
/// many triangles, or hit where it folds round, is one candidate.
pub fn along_ray<K: PartialEq>(hits: impl IntoIterator<Item = (K, f64)>) -> Vec<(K, f64)> {
    let mut all: Vec<(K, f64)> = hits.into_iter().filter(|(_, t)| t.is_finite()).collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out: Vec<(K, f64)> = Vec::with_capacity(all.len());
    for (k, t) in all {
        if !out.iter().any(|(o, _)| *o == k) {
            out.push((k, t));
        }
    }
    out
}

/// The candidate `step` places on from `index` among `n` (wrapping round).
pub fn stepped(index: usize, n: usize, step: i32) -> usize {
    if n == 0 {
        return 0;
    }
    (index as i64 + step as i64).rem_euclid(n as i64) as usize
}

/// Seconds the cursor rests before Select Other offers what lies behind.
pub const REST_SECONDS: f64 = 1.0;

/// Pixels the cursor may drift and still rest.
pub const REST_PX: f32 = 3.0;

/// When Select Other may open on its own: the cursor rested long enough at one place, no
/// click there since it came to rest (a click takes what it shows; the chip coming up
/// again under a still cursor covered the model after every pick), and no menu or popup
/// open (it covered the menu's rows).
pub fn may_open(rested: f64, clicked_here: bool, popup_open: bool) -> bool {
    rested >= REST_SECONDS && !clicked_here && !popup_open
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stack of plates seen from above: the top face of the front plate at t = 100,
    /// the next plate's top at 105, the bottom plate's at 110.
    #[test]
    fn the_front_face_comes_first_and_each_face_once() {
        let hits = vec![
            ("B:Top", 105.0),
            ("A:Bottom", 104.9),
            ("A:Top", 100.0),
            ("A:Top", 100.2),
            ("C:Top", 110.0),
            ("B:Bottom", f64::NAN),
        ];
        let order = along_ray(hits);
        let keys: Vec<_> = order.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ["A:Top", "A:Bottom", "B:Top", "C:Top"]);
        assert_eq!(order[0].1, 100.0);
    }

    #[test]
    fn edges_behind_another_face_are_hidden() {
        // 500 mm from the eye, a pixel ~0.5 mm there: the slack of 2 px is ~1 mm.
        let s = slack(0.5, 2.0, 40.0);
        assert!((s - 1.0).abs() < 1e-12);
        let front = Some(FrontHit {
            t: 500.0,
            bounds: false,
        });
        // The next plate's edge 5 mm behind the face under the cursor: hidden (the old
        // 2 % margin, 10 mm here, let it win over the face).
        assert!(!shows_past(505.0, front, s));
        assert!(shows_past(505.0, front, 0.02 * 505.0));
        // An edge flush with the face (the plate below's rim under this plate's side).
        assert!(shows_past(500.5, front, s));
        // Nothing hit: an edge on the silhouette.
        assert!(shows_past(505.0, None, s));
    }

    #[test]
    fn an_edge_of_the_face_under_the_cursor_stays_pickable() {
        // A few pixels off the edge, at a grazing view the face it bounds is hit well in
        // front of the edge's point nearest the ray.
        let own = Some(FrontHit {
            t: 480.0,
            bounds: true,
        });
        assert!(shows_past(500.0, own, slack(0.5, 2.0, 40.0)));
        // A hole's far rim seen through the hole: the ray meets the hole's wall, which
        // the rim bounds.
        assert!(shows_past(530.0, own, 0.0));
    }

    #[test]
    fn stepping_wraps_round() {
        assert_eq!(stepped(0, 3, 1), 1);
        assert_eq!(stepped(2, 3, 1), 0);
        assert_eq!(stepped(0, 3, -1), 2);
        assert_eq!(stepped(0, 0, 1), 0);
    }

    #[test]
    fn select_other_waits_for_a_still_cursor() {
        assert!(!may_open(0.5, false, false));
        assert!(may_open(REST_SECONDS, false, false));
        // The pick just made under the still cursor, or an open menu.
        assert!(!may_open(5.0, true, false));
        assert!(!may_open(5.0, false, true));
    }
}
