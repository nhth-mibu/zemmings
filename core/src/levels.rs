//! Level generator and the 30 built-in levels. Each level is assembled from
//! terrain segments, and every segment also records the moves that solve it,
//! so each level ships with a verified solution (used by tests and the title demo).

use crate::sim::{Cell, Sim, Skill, State};

#[derive(Clone, Debug)]
pub struct Level {
    pub name: String,
    pub hint: String,
    pub world: usize,
    pub index: usize,
    pub w: i32,
    pub h: i32,
    pub grid: Vec<Cell>,
    pub entrance: (i32, i32),
    pub exit: (i32, i32),
    pub count: u32,
    pub need: u32,
    pub rate: u32,
    pub time_s: u32,
    pub skills: [u32; 8],
    pub solution: Vec<Step>,
}

impl Level {
    pub fn cell(&self, x: i32, y: i32) -> Cell {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return Cell::Air;
        }
        self.grid[(y * self.w + x) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Any,
    Nth(u32),
    Same(usize),
    FirstSpawns(u32),
}

#[derive(Clone, Debug)]
pub struct Step {
    pub skill: Skill,
    pub at: Option<(i32, i32)>,
    pub need_state: Option<State>,
    pub who: Who,
    pub seq: bool,
    pub delay: u32,
}

impl Step {
    fn at(skill: Skill, x: i32, y: i32) -> Step {
        Step {
            skill,
            at: Some((x, y)),
            need_state: None,
            who: Who::Any,
            seq: true,
            delay: 0,
        }
    }
}

pub const WORLD_NAMES: [&str; 3] = ["Meadow Isles", "Frost Glacier", "Ember Peaks"];
pub const WORLD_BLURB: [&str; 3] = [
    "Sunny floating islands. Learn every skill.",
    "Icy shelves, cold water and steel. Combine your tools.",
    "Lava and ash. Tight counts and fast crowds.",
];

#[derive(Clone, Copy, Debug)]
enum Seg {
    Flat(i32),
    Exit(i32),
    ExitAt(i32, i32),
    Bump(i32),
    Gap(i32),
    Up(i32),
    Down(i32),
    Hill(i32, i32),
    SteelHill(i32, i32),
    Shaft(i32, i32),
    Tower(i32, i32),
    BurstWall,
}

const TOP: i32 = -1;

struct Spec {
    name: &'static str,
    hint: &'static str,
    start_h: i32,
    segs: Vec<Seg>,
    count: u32,
    need: u32,
    rate: u32,
    time: u32,
    skills: Vec<(Skill, u32)>,
    hold: Option<i32>,
    spawn_skills: Vec<(Skill, u32)>,
    entrance_x: i32,
    extra: Vec<Step>,
}

fn spec(name: &'static str, hint: &'static str, segs: Vec<Seg>) -> Spec {
    Spec {
        name,
        hint,
        start_h: 4,
        segs,
        count: 10,
        need: 7,
        rate: 50,
        time: 240,
        skills: vec![],
        hold: None,
        spawn_skills: vec![],
        entrance_x: 3,
        extra: vec![],
    }
}

impl Spec {
    fn h(mut self, h: i32) -> Self {
        self.start_h = h;
        self
    }
    fn n(mut self, count: u32, need: u32) -> Self {
        self.count = count;
        self.need = need;
        self
    }
    fn rate(mut self, r: u32) -> Self {
        self.rate = r;
        self
    }
    fn time(mut self, t: u32) -> Self {
        self.time = t;
        self
    }
    fn sk(mut self, s: &[(Skill, u32)]) -> Self {
        self.skills = s.to_vec();
        self
    }
    fn hold(mut self, x: i32) -> Self {
        self.hold = Some(x);
        self
    }
    fn spawn(mut self, s: Skill, n: u32) -> Self {
        self.spawn_skills.push((s, n));
        self
    }
}

fn build(sp: Spec, world: usize, index: usize) -> Level {
    let mut cols: Vec<i32> = Vec::new();
    let mut ops: Vec<(i32, i32, i32, i32, Cell)> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    let mut h = sp.start_h;
    let mut exit = (0, 0);
    let worker = if sp.hold.is_some() {
        Who::Nth(0)
    } else {
        Who::Any
    };
    let flat_ok = |cols: &Vec<i32>, from: i32, h: i32| -> bool {
        from >= 0 && (from as usize..cols.len()).all(|i| cols[i] == h)
    };
    for seg in sp.segs.iter().copied() {
        let x0 = cols.len() as i32;
        match seg {
            Seg::Flat(n) => cols.extend(std::iter::repeat(h).take(n as usize)),
            Seg::Exit(n) => {
                cols.extend(std::iter::repeat(h).take(n as usize));
                exit = (x0 + n / 2, h);
            }
            Seg::ExitAt(n, off) => {
                cols.extend(std::iter::repeat(h).take(n as usize));
                exit = (x0 + off, h);
            }
            Seg::Bump(n) => {
                for i in 0..n {
                    cols.push(if i == 0 || i == n - 1 { h } else { h + 1 });
                }
            }
            Seg::Gap(n) => {
                cols.extend(std::iter::repeat(0).take(n as usize));
                ops.push((x0, 0, n, 2.min(h - 2).max(1), Cell::Hazard));
                let first = steps.len();
                let mut s = Step::at(Skill::Bridge, x0 - 1, h);
                s.who = worker;
                steps.push(s);
                if n > 6 {
                    let mut s = Step::at(Skill::Bridge, x0 + 3, h);
                    s.need_state = Some(State::Bridge);
                    s.who = Who::Same(first);
                    steps.push(s);
                }
            }
            Seg::Up(dh) => {
                assert!(
                    flat_ok(&cols, x0 - dh, h),
                    "{}: no room for stairs",
                    sp.name
                );
                let mut s = Step::at(Skill::Stairs, x0 - dh, h);
                s.who = worker;
                steps.push(s);
                h += dh;
            }
            Seg::Down(dh) => h -= dh,
            Seg::Hill(hh, n) => {
                cols.extend(std::iter::repeat(h + hh).take(n as usize));
                let mut s = Step::at(Skill::Tunnel, x0 - 1, h);
                s.who = worker;
                steps.push(s);
            }
            Seg::SteelHill(hh, n) => {
                assert!(
                    flat_ok(&cols, x0 - hh, h),
                    "{}: no room for stairs",
                    sp.name
                );
                cols.extend(std::iter::repeat(h + hh).take(n as usize));
                ops.push((x0, h, n, hh, Cell::Steel));
                let mut s = Step::at(Skill::Stairs, x0 - hh, h);
                s.who = worker;
                steps.push(s);
            }
            Seg::Shaft(d, n) => {
                cols.extend(std::iter::repeat(h).take(n as usize));
                ops.push((x0 + 2, h - d, n - 2, 2, Cell::Air));
                ops.push((x0 + n - 2, h - d + 2, 1, TOP, Cell::Steel));
                let mut s = Step::at(Skill::Drill, x0 + 3, h);
                s.who = worker;
                steps.push(s);
                h -= d;
            }
            Seg::Tower(hh, n) => {
                cols.extend(std::iter::repeat(h + hh).take(n as usize));
                ops.push((x0, h, 1, hh, Cell::Steel));
                let mut t = h + hh - 2;
                while t > h {
                    cols.push(t);
                    t -= 2;
                }
            }
            Seg::BurstWall => {
                cols.extend([h, h]);
                ops.push((x0, h, 2, TOP, Cell::Earth));
                let first = steps.len();
                let mut s = Step::at(Skill::Block, x0 - 1, h);
                s.who = worker;
                steps.push(s);
                steps.push(Step {
                    skill: Skill::Burst,
                    at: None,
                    need_state: Some(State::Blocking),
                    who: Who::Same(first),
                    seq: true,
                    delay: 4,
                });
            }
        }
    }
    let w = cols.len() as i32;
    let maxh = cols.iter().copied().max().unwrap_or(4);
    let hgt = (maxh + 9).max(18);
    let mut grid = vec![Cell::Air; (w * hgt) as usize];
    for (x, &c) in cols.iter().enumerate() {
        for y in 0..c {
            grid[(y * w + x as i32) as usize] = Cell::Earth;
        }
    }
    for (x, y, rw, rh, c) in ops {
        let rh = if rh == TOP { hgt - y } else { rh };
        for yy in y..y + rh {
            for xx in x..x + rw {
                if xx >= 0 && xx < w && yy >= 0 && yy < hgt {
                    grid[(yy * w + xx) as usize] = c;
                }
            }
        }
    }
    let ex = sp.entrance_x;
    let entrance = (ex, cols[ex as usize] + 4);

    // Final solution order: spawn skills, then the hold blocker, then the route, then release the hold.
    let mut solution: Vec<Step> = Vec::new();
    for (s, n) in &sp.spawn_skills {
        solution.push(Step {
            skill: *s,
            at: None,
            need_state: None,
            who: Who::FirstSpawns(*n),
            seq: false,
            delay: 0,
        });
    }
    let offset = solution.len() + usize::from(sp.hold.is_some());
    if let Some(bx) = sp.hold {
        solution.push(Step {
            skill: Skill::Block,
            at: Some((bx, sp.start_h)),
            need_state: None,
            who: Who::Nth(1),
            seq: false,
            delay: 0,
        });
    }
    let hold_idx = offset.wrapping_sub(1);
    for (i, mut s) in steps.into_iter().enumerate() {
        if let Who::Same(j) = s.who {
            s.who = Who::Same(j + offset);
        }
        if i == 0 {
            s.seq = false;
        }
        solution.push(s);
    }
    if sp.hold.is_some() {
        solution.push(Step {
            skill: Skill::Burst,
            at: None,
            need_state: Some(State::Blocking),
            who: Who::Same(hold_idx),
            seq: true,
            delay: 60,
        });
    }
    solution.extend(sp.extra);

    let mut skills = [0u32; 8];
    for (s, n) in sp.skills {
        skills[s.index()] = n;
    }
    Level {
        name: sp.name.to_string(),
        hint: sp.hint.to_string(),
        world,
        index,
        w,
        h: hgt,
        grid,
        entrance,
        exit,
        count: sp.count,
        need: sp.need,
        rate: sp.rate,
        time_s: sp.time,
        skills,
        solution,
    }
}

use Seg::*;
use Skill::*;

fn specs() -> Vec<Vec<Spec>> {
    let meadow = vec![
        spec(
            "First Steps",
            "Just watch them walk. Bloomlings love the glowing gate.",
            vec![Flat(12), Bump(6), Flat(6), Down(2), Exit(12)],
        )
        .n(10, 5),
        spec(
            "Mind the Gap",
            "Click Bridge, then click a walker right at the water's edge.",
            vec![Flat(14), Gap(4), Exit(14)],
        )
        .sk(&[(Bridge, 2)]),
        spec(
            "Step Up",
            "Start Stairs a few cells before the wall.",
            vec![Flat(12), Up(3), Flat(8), Down(3), Exit(12)],
        )
        .sk(&[(Stairs, 2)]),
        spec(
            "Leap of Faith",
            "That drop is too deep. Give gliders a parasol.",
            vec![Flat(14), Down(11), Exit(14)],
        )
        .h(14)
        .sk(&[(Glide, 10)])
        .spawn(Glide, 8),
        spec(
            "Climb Time",
            "Climbers scale the steel tower. Hand out Climb early.",
            vec![Flat(14), Tower(10, 4), Exit(12)],
        )
        .sk(&[(Climb, 9)])
        .spawn(Climb, 8),
        spec(
            "Dig Deep",
            "The gate is in the cave below. Drill down.",
            vec![Flat(10), Shaft(5, 12), Exit(12)],
        )
        .h(8)
        .sk(&[(Drill, 2)]),
        spec(
            "Through the Hill",
            "Too tall for stairs. Tunnel through.",
            vec![Flat(12), Hill(9, 6), Exit(12)],
        )
        .n(12, 8)
        .sk(&[(Tunnel, 2), (Stairs, 2)]),
        spec(
            "Turn Around",
            "The gate is behind them. Use Block to turn the crowd.",
            vec![ExitAt(26, 4), Gap(6), Flat(4)],
        )
        .n(12, 10)
        .sk(&[(Block, 2)]),
        spec(
            "Pop the Wall",
            "Block next to the wall, then Burst the blocker.",
            vec![Flat(14), BurstWall, Exit(12)],
        )
        .sk(&[(Block, 1), (Burst, 1)]),
        spec(
            "Meadow Finale",
            "Bridge, stairs, then drill. In that order.",
            vec![
                Flat(12),
                Gap(5),
                Flat(8),
                Up(4),
                Flat(10),
                Shaft(4, 10),
                Exit(10),
            ],
        )
        .n(16, 12)
        .time(300)
        .sk(&[(Bridge, 2), (Stairs, 2), (Drill, 2), (Block, 1)]),
    ];
    let frost = vec![
        spec(
            "Cold Open",
            "One bridge is not enough. Click the bridger again mid-build.",
            vec![Flat(10), Gap(8), Exit(10)],
        )
        .n(10, 8)
        .sk(&[(Bridge, 2)]),
        spec(
            "Steel Nerves",
            "Steel cannot be dug. Pick the right tool for each obstacle.",
            vec![Flat(12), SteelHill(4, 5), Flat(8), Hill(8, 4), Exit(10)],
        )
        .n(12, 8)
        .sk(&[(Stairs, 1), (Tunnel, 1), (Drill, 2)]),
        spec(
            "Ice Shelf",
            "Up the shelf, over the meltwater.",
            vec![Flat(10), Up(5), Flat(8), Gap(5), Flat(6), Down(3), Exit(10)],
        )
        .h(6)
        .n(14, 10)
        .sk(&[(Stairs, 1), (Bridge, 1), (Block, 1)]),
        spec(
            "Frozen Network",
            "Two layers of ice tunnels. Two drills, no spares.",
            vec![Flat(10), Shaft(4, 10), Shaft(4, 10), Exit(8)],
        )
        .h(12)
        .n(14, 10)
        .sk(&[(Drill, 2)]),
        spec(
            "Athletes",
            "Climb the spire, then bridge the crevasse.",
            vec![Flat(12), Tower(11, 4), Flat(6), Gap(4), Exit(10)],
        )
        .n(12, 9)
        .sk(&[(Climb, 12), (Bridge, 1)])
        .spawn(Climb, 12),
        spec(
            "Hold Them Back",
            "They pour out fast. Block the crowd while one walker builds, then pop the blocker.",
            vec![Flat(16), Gap(6), Flat(6), Up(5), Exit(12)],
        )
        .n(20, 15)
        .rate(90)
        .sk(&[(Bridge, 1), (Block, 1), (Stairs, 1), (Burst, 1)])
        .hold(10),
        spec(
            "Crevasse",
            "Drill into the ice, then bridge from inside the tunnel.",
            vec![Flat(10), Shaft(5, 12), Gap(5), Exit(10)],
        )
        .h(10)
        .n(13, 10)
        .sk(&[(Drill, 1), (Bridge, 1), (Tunnel, 1)]),
        spec(
            "Glacier Wall",
            "Tunnel, stairs, and a long bridge.",
            vec![
                Flat(12),
                Hill(10, 5),
                Flat(8),
                SteelHill(4, 4),
                Flat(8),
                Gap(7),
                Exit(10),
            ],
        )
        .n(16, 12)
        .time(300)
        .sk(&[(Tunnel, 1), (Stairs, 1), (Bridge, 2)]),
        spec(
            "Avalanche",
            "Pop through the snow wall, then drill down.",
            vec![Flat(12), BurstWall, Flat(6), Shaft(6, 10), Exit(10)],
        )
        .h(10)
        .n(14, 10)
        .sk(&[(Block, 1), (Burst, 1), (Drill, 1), (Stairs, 1)]),
        spec(
            "Frost Finale",
            "Everything you learned, in one long trek.",
            vec![
                Flat(12),
                Gap(5),
                Flat(8),
                Up(5),
                Flat(6),
                Hill(9, 4),
                Flat(6),
                Shaft(4, 10),
                Gap(8),
                Exit(10),
            ],
        )
        .h(6)
        .n(20, 14)
        .time(360)
        .sk(&[
            (Bridge, 3),
            (Stairs, 1),
            (Tunnel, 1),
            (Drill, 1),
            (Block, 1),
        ]),
    ];
    let ember = vec![
        spec(
            "Hot Steps",
            "Two lava pools, two bridges.",
            vec![Flat(10), Gap(5), Flat(5), Gap(5), Exit(10)],
        )
        .n(15, 12)
        .rate(60)
        .sk(&[(Bridge, 2)]),
        spec(
            "Magma Chamber",
            "Drill into the chamber, cross the magma, climb out.",
            vec![Flat(10), Shaft(6, 12), Gap(6), Flat(8), Up(4), Exit(10)],
        )
        .h(12)
        .n(16, 12)
        .sk(&[(Drill, 1), (Bridge, 1), (Stairs, 1)]),
        spec(
            "Ash Cliffs",
            "Climb the basalt spire and glide into the valley.",
            vec![Flat(12), Tower(10, 3), Flat(4), Down(10), Exit(12)],
        )
        .h(14)
        .n(12, 9)
        .sk(&[(Climb, 12), (Glide, 12)])
        .spawn(Climb, 11)
        .spawn(Glide, 11),
        spec(
            "Obsidian",
            "Obsidian cannot be dug. Build over it.",
            vec![
                Flat(12),
                SteelHill(5, 4),
                Flat(6),
                SteelHill(3, 3),
                Flat(6),
                Gap(6),
                Exit(10),
            ],
        )
        .n(15, 12)
        .sk(&[(Stairs, 2), (Bridge, 1)]),
        spec(
            "Fuse",
            "Two ash walls, two pops.",
            vec![Flat(14), BurstWall, Flat(8), BurstWall, Exit(10)],
        )
        .n(15, 10)
        .sk(&[(Block, 2), (Burst, 2)]),
        spec(
            "Holdout",
            "A fast crowd and a lava pit. Hold them until the way is clear.",
            vec![Flat(16), Gap(6), Flat(8), Hill(9, 4), Exit(8)],
        )
        .n(22, 16)
        .rate(95)
        .sk(&[(Bridge, 1), (Block, 1), (Tunnel, 1), (Burst, 1)])
        .hold(10),
        spec(
            "Lava Tubes",
            "Two layers of tubes, then a lava river.",
            vec![Flat(10), Shaft(5, 10), Shaft(5, 10), Gap(6), Exit(10)],
        )
        .h(14)
        .n(18, 14)
        .sk(&[(Drill, 2), (Bridge, 1)]),
        spec(
            "Inferno Ridge",
            "Up, up, through, down and across.",
            vec![
                Flat(12),
                Up(6),
                Flat(8),
                Up(6),
                Flat(8),
                Hill(10, 4),
                Flat(6),
                Down(6),
                Flat(6),
                Gap(6),
                Exit(10),
            ],
        )
        .h(5)
        .n(18, 14)
        .time(300)
        .sk(&[(Stairs, 2), (Tunnel, 1), (Bridge, 1)]),
        spec(
            "Volcano Heart",
            "Hold the crowd, double bridge the magma, drill to the gate.",
            vec![Flat(16), Gap(9), Flat(6), Shaft(5, 10), Exit(10)],
        )
        .h(12)
        .n(24, 18)
        .rate(90)
        .time(300)
        .sk(&[(Bridge, 2), (Block, 1), (Burst, 1), (Drill, 1)])
        .hold(10),
        spec(
            "Grand Eruption",
            "The final trek. Every skill, no waste.",
            vec![
                Flat(14),
                Gap(6),
                Flat(8),
                Up(5),
                Flat(6),
                Hill(9, 4),
                Flat(6),
                BurstWall,
                Flat(6),
                Shaft(5, 10),
                Gap(7),
                Exit(10),
            ],
        )
        .h(8)
        .n(30, 20)
        .rate(70)
        .time(420)
        .sk(&[
            (Bridge, 3),
            (Stairs, 1),
            (Tunnel, 1),
            (Block, 2),
            (Burst, 1),
            (Drill, 1),
        ]),
    ];
    let mut v = vec![meadow, frost, ember];
    // Level 1-8: the crowd must be turned back towards a gate behind the entrance.
    let turn = &mut v[0][7];
    turn.entrance_x = 14;
    turn.extra.push(Step {
        skill: Block,
        at: Some((20, 4)),
        need_state: None,
        who: Who::Any,
        seq: false,
        delay: 0,
    });
    v
}

/// All levels, as worlds[world][level].
pub fn all_levels() -> Vec<Vec<Level>> {
    specs()
        .into_iter()
        .enumerate()
        .map(|(wi, list)| {
            list.into_iter()
                .enumerate()
                .map(|(li, sp)| {
                    let mut lv = build(sp, wi, li);
                    // 1-8 has no route steps of its own besides the extra blocker.
                    if wi == 0 && li == 7 {
                        lv.solution.retain(|s| s.skill == Skill::Block);
                    }
                    lv
                })
                .collect()
        })
        .collect()
}

/// Plays a level's built-in solution step by step.
#[derive(Clone, Default)]
pub struct SolutionPlayer {
    done: Vec<Option<(u32, u32)>>,
    given: Vec<u32>,
}

impl SolutionPlayer {
    pub fn new(level: &Level) -> Self {
        SolutionPlayer {
            done: vec![None; level.solution.len()],
            given: vec![0; level.solution.len()],
        }
    }

    pub fn update(&mut self, sim: &mut Sim) {
        let steps = sim.level.solution.clone();
        for (i, st) in steps.iter().enumerate() {
            if self.done[i].is_some() {
                continue;
            }
            if st.seq && i > 0 {
                match self.done[i - 1] {
                    None => continue,
                    Some((t, _)) if sim.tick < t + st.delay => continue,
                    _ => {}
                }
            }
            if let Who::FirstSpawns(n) = st.who {
                for wi in 0..sim.walkers.len() {
                    if (sim.walkers[wi].id as u32) < n && self.given[i] <= sim.walkers[wi].id {
                        if sim.assign(wi, st.skill) {
                            self.given[i] = sim.walkers[wi].id + 1;
                        }
                    }
                }
                if self.given[i] >= n || sim.spawned >= sim.level.count {
                    self.done[i] = Some((sim.tick, 0));
                }
                continue;
            }
            for wi in 0..sim.walkers.len() {
                let w = &sim.walkers[wi];
                let who_ok = match st.who {
                    Who::Any => true,
                    Who::Nth(k) => w.id == k,
                    Who::Same(j) => self.done.get(j).copied().flatten().map(|d| d.1) == Some(w.id),
                    Who::FirstSpawns(_) => false,
                };
                if !who_ok {
                    continue;
                }
                if let Some((x, y)) = st.at {
                    if w.x != x || w.y != y || w.dir != 1 {
                        continue;
                    }
                }
                let ground = matches!(
                    st.skill,
                    Skill::Block | Skill::Stairs | Skill::Bridge | Skill::Tunnel | Skill::Drill
                );
                let state_ok = match st.need_state {
                    Some(s) => w.state == s,
                    None => !ground || w.state == State::Walking,
                };
                if !state_ok {
                    continue;
                }
                if sim.assign(wi, st.skill) {
                    self.done[i] = Some((sim.tick, sim.walkers[wi].id));
                    break;
                }
            }
        }
    }
}

/// Runs a level to the end, optionally playing its solution. Returns the number saved.
pub fn run_level(level: &Level, with_solution: bool) -> Sim {
    let mut sim = Sim::new(level);
    let mut player = SolutionPlayer::new(level);
    let limit = level.time_s * 20 + 10;
    while !sim.finished && sim.tick < limit {
        if with_solution {
            player.update(&mut sim);
        }
        sim.step();
        sim.events.clear();
    }
    sim
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_levels() {
        let all = all_levels();
        assert_eq!(all.len(), 3);
        for w in &all {
            assert_eq!(w.len(), 10);
        }
    }

    #[test]
    fn every_level_is_solvable() {
        let mut fails = Vec::new();
        for w in all_levels() {
            for lv in w {
                let sim = run_level(&lv, true);
                println!(
                    "{}-{} {:<18} saved {:>2}/{:<2} need {:>2} dead {:>2} t={}s",
                    lv.world + 1,
                    lv.index + 1,
                    lv.name,
                    sim.saved,
                    lv.count,
                    lv.need,
                    sim.dead,
                    sim.tick / 20
                );
                if sim.saved < lv.need {
                    fails.push(format!("{}-{} {}", lv.world + 1, lv.index + 1, lv.name));
                }
            }
        }
        assert!(fails.is_empty(), "unsolved: {:?}", fails);
    }

    #[test]
    fn levels_need_skills() {
        let mut trivial = Vec::new();
        for w in all_levels() {
            for lv in w {
                if lv.world == 0 && lv.index == 0 {
                    continue;
                }
                let sim = run_level(&lv, false);
                if sim.saved >= lv.need {
                    trivial.push(lv.name.clone());
                }
            }
        }
        assert!(trivial.is_empty(), "solvable without skills: {:?}", trivial);
    }
}
