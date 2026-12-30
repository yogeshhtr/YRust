//! Where a widget is. Its place belongs to one screen, known by the name Windows gives the device: when that screen is off, asleep
//! or numbered anew, the widget waits on the bar's screen and goes home when its own is back.
use super::*;

/// From the screen's top left corner.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Spot {
    x: i32,
    y: i32,
    of: (i32, i32), // the screen's size when the widget was put there
    screen: String, // empty: from an earlier version, x and y are the desktop's
}

pub(super) struct Screen {
    pub id: String,
    pub at: [i32; 4], // left, top, right, bottom
}

/// A place `v` of a widget `w` long, on a screen that was `was` long and is `is` now: as near to the same edge as before.
fn along(v: i32, w: i32, was: i32, is: i32) -> i32 {
    let v = if was != is && was > w { (i64::from(v) * i64::from(is - w) / i64::from(was - w)) as i32 } else { v };
    v.min(is - w).max(0)
}

impl Spot {
    /// "1200 40 1920 1080 \\?\DISPLAY#…", or "1200 40" of an earlier version.
    pub fn read(s: &str) -> Option<Spot> {
        let mut w = s.split_whitespace();
        let mut number = || w.next().and_then(|n| n.parse::<i32>().ok());
        let (x, y) = (number()?, number()?);
        let of = (number().unwrap_or(0), number().unwrap_or(0));
        let screen = w.collect::<Vec<_>>().join(" ");
        Some(if screen.is_empty() { Spot { x, y, of: (0, 0), screen } } else { Spot { x, y, of, screen } })
    }

    pub fn write(&self) -> String {
        if self.screen.is_empty() { format!("{} {}", self.x, self.y) } else { format!("{} {} {} {} {}", self.x, self.y, self.of.0, self.of.1, self.screen) }
    }

    /// The spot of a widget that is at `at` now. None: its middle is on no screen.
    pub fn at(at: (i32, i32), size: (i32, i32), screens: &[Screen]) -> Option<Spot> {
        let mid = (at.0 + size.0 / 2, at.1 + size.1 / 2);
        let s = screens.iter().find(|s| (s.at[0]..s.at[2]).contains(&mid.0) && (s.at[1]..s.at[3]).contains(&mid.1))?;
        Some(Spot { x: at.0 - s.at[0], y: at.1 - s.at[1], of: (s.at[2] - s.at[0], s.at[3] - s.at[1]), screen: s.id.clone() })
    }

    /// The same with a screen's name, when it had none.
    pub fn named(&self, size: (i32, i32), screens: &[Screen]) -> Option<Spot> {
        if self.screen.is_empty() { Spot::at((self.x, self.y), size, screens) } else { None }
    }

    /// Where that is now. None: its screen is not there.
    fn now(&self, (w, h): (i32, i32), screens: &[Screen]) -> Option<(i32, i32)> {
        let s = screens.iter().find(|s| s.id == self.screen)?;
        Some((s.at[0] + along(self.x, w, self.of.0, s.at[2] - s.at[0]), s.at[1] + along(self.y, h, self.of.1, s.at[3] - s.at[1])))
    }
}

/// Where the widgets (size, spot) go: each to its own spot, the ones without a screen to what is free on `spare`.
pub(super) fn layout(widgets: &[((i32, i32), Option<Spot>)], screens: &[Screen], spare: RECT, gap: i32) -> Vec<(i32, i32)> {
    let mut at: Vec<Option<(i32, i32)>> = widgets.iter().map(|(size, spot)| spot.as_ref().and_then(|s| s.now(*size, screens))).collect();
    let rect = |(x, y): (i32, i32), (w, h): (i32, i32)| RECT { left: x, top: y, right: x + w, bottom: y + h };
    let mut taken: Vec<RECT> = at.iter().zip(widgets).filter_map(|(p, (size, _))| p.map(|p| rect(p, *size))).collect();
    for (p, (size, _)) in at.iter_mut().zip(widgets) {
        if p.is_none() {
            let new = free(spare, &taken, *size, gap);
            taken.push(rect(new, *size));
            *p = Some(new);
        }
    }
    at.into_iter().flatten().collect()
}

/// The first free place from the top right corner of `area` down, then further left.
pub(super) fn free(area: RECT, taken: &[RECT], (w, h): (i32, i32), gap: i32) -> (i32, i32) {
    let corner = (area.right - gap - w, area.top + gap);
    let mut x = corner.0;
    while x >= area.left + gap {
        let mut y = corner.1;
        while y + h + gap <= area.bottom {
            match taken.iter().find(|t| x < t.right + gap && t.left < x + w + gap && y < t.bottom + gap && t.top < y + h + gap) {
                Some(t) => y = t.bottom + gap,
                None => return (x, y),
            }
        }
        x -= gap;
    }
    corner
}

/// Moved so that it is whole on `area`.
pub(super) fn inside(area: RECT, (x, y): (i32, i32), (w, h): (i32, i32)) -> (i32, i32) {
    (x.min(area.right - w).max(area.left), y.min(area.bottom - h).max(area.top))
}

type Seen = (Vec<(String, [i32; 4], bool)>, Vec<String>);
thread_local!(static SEEN: RefCell<Seen> = const { RefCell::new((Vec::new(), Vec::new())) }); // the monitors and their devices' names

/// The screens changed: their names are asked again.
pub(super) fn forget() {
    SEEN.take();
}

pub(super) unsafe fn screens() -> Vec<Screen> {
    let mons = crate::barmon::all();
    SEEN.with_borrow_mut(|(seen, ids)| {
        if *seen != mons {
            *ids = mons.iter().map(|m| yrust_common::bar_displays::monitor_key(&wide(&m.0)).unwrap_or_else(|| m.0.clone())).collect();
            *seen = mons;
        }
        seen.iter().zip(ids.iter()).map(|(m, id)| Screen { id: id.clone(), at: m.1 }).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: [i32; 4] = [0, 0, 1920, 1080];
    const ABOVE: [i32; 4] = [0, -1080, 1920, 0];
    const SIZE: (i32, i32) = (300, 100);

    fn screen(id: &str, at: [i32; 4]) -> Screen {
        Screen { id: id.into(), at }
    }

    fn rect(r: [i32; 4]) -> RECT {
        RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] }
    }

    #[test]
    fn a_widget_goes_home_when_its_screen_is_back() {
        let both = [screen("a", LAPTOP), screen("b", ABOVE)];
        let (clock, todo) = (Spot::at((1600, 20), SIZE, &both), Spot::at((1540, -858), SIZE, &both));
        let all = [(SIZE, clock), (SIZE, todo)];
        assert_eq!(layout(&all, &both, rect(LAPTOP), 20), [(1600, 20), (1540, -858)]);
        // the upper screen sleeps: the other widget does not move, and nothing is on top of it
        assert_eq!(layout(&all, &both[..1], rect(LAPTOP), 20), [(1600, 20), (1600, 140)]);
        assert_eq!(layout(&all, &both, rect(LAPTOP), 20), [(1600, 20), (1540, -858)]);
        // the same screen, now to the right of the other
        let moved = [screen("b", [1920, 0, 3840, 1080]), screen("a", LAPTOP)];
        assert_eq!(layout(&all, &moved, rect(LAPTOP), 20), [(1600, 20), (3460, 222)]);
    }

    #[test]
    fn another_resolution_keeps_the_edge() {
        let s = Spot::at((1620, 980), SIZE, &[screen("a", LAPTOP)]).unwrap();
        assert_eq!(s.now(SIZE, &[screen("a", [0, 0, 1280, 720])]), Some((980, 620)));
        assert_eq!(s.now(SIZE, &[screen("a", LAPTOP)]), Some((1620, 980)));
        assert_eq!(s.now((500, 400), &[screen("a", LAPTOP)]), Some((1420, 680))); // it grew
        assert_eq!(s.now((5000, 100), &[screen("a", LAPTOP)]), Some((0, 980)));
    }

    #[test]
    fn a_spot_is_read_as_it_was_written() {
        for s in [r"1200 -40", r"10 20 1920 1080 \\?\DISPLAY#GSM5B08#5&1a&0&UID4353#{e6f0}"] {
            assert_eq!(Spot::read(s).unwrap().write(), s);
        }
        assert_eq!((Spot::read(""), Spot::read("12")), (None, None));
        let old = Spot::read("1540 -858").unwrap();
        assert_eq!(old.now(SIZE, &[screen("a", LAPTOP)]), None);
        assert_eq!(old.named(SIZE, &[screen("a", LAPTOP)]), None); // its screen is off: asked again later
        assert_eq!(old.named(SIZE, &[screen("b", ABOVE)]).unwrap().write(), "1540 222 1920 1080 b");
    }

    #[test]
    fn a_new_one_goes_down_the_right_side_and_then_left() {
        let area = rect([0, 0, 1000, 600]);
        let at = layout(&[((200, 250), None), ((200, 250), None), ((200, 250), None), ((200, 250), None)], &[], area, 10);
        assert_eq!(at, [(790, 10), (790, 270), (580, 10), (580, 270)]);
        assert_eq!(free(area, &[area], (200, 250), 10), (790, 10)); // no room at all: on top of the others
        assert_eq!((inside(area, (1900, 700), (200, 100)), inside(area, (-50, 20), (200, 100))), ((800, 500), (0, 20)));
    }
}
