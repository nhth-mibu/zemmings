//! Deterministic tick-based simulation of the walkers and the terrain grid.
//! Coordinates: x grows to the right, y grows upwards, cell (0,0) is bottom-left.

use crate::levels::Level;

pub const TPS: f32 = 20.0;
pub const MAX_SAFE_FALL: i32 = 6;
pub const BUILD_STEPS: u32 = 6;
pub const BURST_TICKS: u32 = 60;

const WALK: u32 = 8;
const FALL: u32 = 3;
const GLIDE: u32 = 7;
const CLIMB: u32 = 10;
const STAIRS: u32 = 12;
const BRIDGE: u32 = 10;
const TUNNEL: u32 = 12;
const DRILL: u32 = 14;
const EXIT: u32 = 16;
const LAND: u32 = 4;
const START_DELAY: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    Earth,
    Steel,
    Brick,
    Hazard,
}

impl Cell {
    pub fn solid(self) -> bool {
        matches!(self, Cell::Earth | Cell::Steel | Cell::Brick)
    }
    pub fn diggable(self) -> bool {
        matches!(self, Cell::Earth | Cell::Brick)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skill {
    Climb,
    Glide,
    Burst,
    Block,
    Stairs,
    Bridge,
    Tunnel,
    Drill,
}

impl Skill {
    pub const ALL: [Skill; 8] = [
        Skill::Climb,
        Skill::Glide,
        Skill::Burst,
        Skill::Block,
        Skill::Stairs,
        Skill::Bridge,
        Skill::Tunnel,
        Skill::Drill,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        match self {
            Skill::Climb => "Climb",
            Skill::Glide => "Glide",
            Skill::Burst => "Burst",
            Skill::Block => "Block",
            Skill::Stairs => "Stairs",
            Skill::Bridge => "Bridge",
            Skill::Tunnel => "Tunnel",
            Skill::Drill => "Drill",
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            Skill::Climb => "Scales any wall. Lasts forever.",
            Skill::Glide => "Opens a leaf parasol, so any fall is safe. Lasts forever.",
            Skill::Burst => "Pops after 3 seconds and blasts the earth around it.",
            Skill::Block => "Stands still and turns everyone around.",
            Skill::Stairs => "Builds 6 steps up and forward.",
            Skill::Bridge => "Lays 6 flat blocks ahead, even over lava and water.",
            Skill::Tunnel => "Digs straight ahead through earth.",
            Skill::Drill => "Drills straight down through earth.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Falling,
    Walking,
    Climbing,
    Blocking,
    Stairs,
    Bridge,
    Tunnel,
    Drill,
    Exiting,
    Saved,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    Splat,
    Hazard,
    Fell,
    Burst,
}

#[derive(Clone, Debug)]
pub struct Walker {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub from: (i32, i32),
    pub dir: i32,
    pub state: State,
    pub wait: u32,
    pub period: u32,
    pub fall: i32,
    pub climber: bool,
    pub glider: bool,
    pub burst: Option<u32>,
    pub count: u32,
    pub dug: bool,
    pub death: Option<Death>,
    pub age: u32,
}

impl Walker {
    pub fn active(&self) -> bool {
        !matches!(self.state, State::Saved | State::Dead)
    }
    /// Progress of the current motion in [0,1], given the fraction of time since the last tick.
    pub fn progress(&self, alpha: f32) -> f32 {
        let p = self.period.max(1) as f32;
        (1.0 - (self.wait as f32 + 1.0 - alpha) / p).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Spawned(u32),
    CellChanged(i32, i32),
    Placed(i32, i32),
    Dug(i32, i32),
    Died {
        id: u32,
        x: i32,
        y: i32,
        kind: Death,
    },
    Saved(u32),
    Exploded(i32, i32),
    Assigned {
        id: u32,
        skill: Skill,
    },
    Landed(u32),
}

#[derive(Clone)]
pub struct Sim {
    pub level: Level,
    pub w: i32,
    pub h: i32,
    pub grid: Vec<Cell>,
    pub walkers: Vec<Walker>,
    pub skills: [u32; 8],
    pub tick: u32,
    pub spawned: u32,
    pub saved: u32,
    pub dead: u32,
    pub rate: u32,
    spawn_timer: u32,
    pub nuking: bool,
    pub events: Vec<Event>,
    pub finished: bool,
    pub time_up: bool,
}

impl Sim {
    pub fn new(level: &Level) -> Sim {
        Sim {
            w: level.w,
            h: level.h,
            grid: level.grid.clone(),
            walkers: Vec::new(),
            skills: level.skills,
            tick: 0,
            spawned: 0,
            saved: 0,
            dead: 0,
            rate: level.rate,
            spawn_timer: START_DELAY,
            nuking: false,
            events: Vec::new(),
            finished: false,
            time_up: false,
            level: level.clone(),
        }
    }

    pub fn get(&self, x: i32, y: i32) -> Cell {
        if x < 0 || x >= self.w || y >= self.h {
            return Cell::Steel;
        }
        if y < 0 {
            return Cell::Air;
        }
        self.grid[(y * self.w + x) as usize]
    }

    pub fn solid(&self, x: i32, y: i32) -> bool {
        self.get(x, y).solid()
    }

    fn set(&mut self, x: i32, y: i32, c: Cell) {
        if x < 0 || x >= self.w || y < 0 || y >= self.h {
            return;
        }
        self.grid[(y * self.w + x) as usize] = c;
        self.events.push(Event::CellChanged(x, y));
    }

    /// Ticks between two releases at the given rate (1..=99).
    pub fn interval(&self) -> u32 {
        6 + (100 - self.rate.clamp(1, 99)) * 6 / 10
    }

    pub fn set_rate(&mut self, r: i32) {
        let min_rate = (self.level.rate as i32).clamp(1, 99);
        self.rate = r.clamp(min_rate, 99) as u32;
    }

    pub fn time_limit(&self) -> u32 {
        self.level.time_s * TPS as u32
    }

    pub fn time_left_secs(&self) -> u32 {
        self.time_limit().saturating_sub(self.tick) / TPS as u32
    }

    pub fn out(&self) -> u32 {
        self.walkers.iter().filter(|w| w.active()).count() as u32
    }

    pub fn success(&self) -> bool {
        self.saved >= self.level.need
    }

    pub fn nuke(&mut self) {
        self.nuking = true;
        for w in self.walkers.iter_mut() {
            if w.active() && w.state != State::Exiting && w.burst.is_none() {
                w.burst = Some(BURST_TICKS);
            }
        }
    }

    pub fn step(&mut self) {
        if self.finished {
            return;
        }
        self.tick += 1;
        if !self.nuking && self.spawned < self.level.count {
            if self.spawn_timer == 0 {
                let (ex, ey) = self.level.entrance;
                let id = self.walkers.len() as u32;
                self.walkers.push(Walker {
                    id,
                    x: ex,
                    y: ey,
                    from: (ex, ey + 1),
                    dir: 1,
                    state: State::Falling,
                    wait: FALL - 1,
                    period: FALL,
                    fall: 0,
                    climber: false,
                    glider: false,
                    burst: None,
                    count: 0,
                    dug: false,
                    death: None,
                    age: 0,
                });
                self.spawned += 1;
                self.events.push(Event::Spawned(id));
                self.spawn_timer = self.interval();
            } else {
                self.spawn_timer -= 1;
            }
        }
        for i in 0..self.walkers.len() {
            self.update_walker(i);
        }
        if self.tick >= self.time_limit() {
            self.finished = true;
            self.time_up = true;
        }
        let busy = self
            .walkers
            .iter()
            .filter(|w| w.active() && w.state != State::Blocking)
            .count();
        if busy == 0 && (self.spawned >= self.level.count || self.nuking) && self.tick > START_DELAY
        {
            self.finished = true;
        }
    }

    fn update_walker(&mut self, i: usize) {
        let mut w = self.walkers[i].clone();
        if !w.active() {
            return;
        }
        w.age += 1;
        if w.state == State::Exiting {
            if w.wait > 0 {
                w.wait -= 1;
            } else {
                w.state = State::Saved;
                self.saved += 1;
                self.events.push(Event::Saved(w.id));
            }
            self.walkers[i] = w;
            return;
        }
        if let Some(t) = w.burst {
            if t <= 1 {
                self.explode(&mut w);
                self.walkers[i] = w;
                return;
            }
            w.burst = Some(t - 1);
        }
        if w.wait > 0 {
            w.wait -= 1;
            self.walkers[i] = w;
            return;
        }
        w.from = (w.x, w.y);
        // Pushed out if a block was built where it stands.
        if self.solid(w.x, w.y) && !self.solid(w.x, w.y + 1) {
            w.y += 1;
        }
        match w.state {
            State::Falling => self.act_fall(&mut w),
            State::Walking => self.act_walk(&mut w),
            State::Climbing => self.act_climb(&mut w),
            State::Blocking => {
                if !self.solid(w.x, w.y - 1) {
                    self.start_fall(&mut w);
                } else {
                    wait(&mut w, 10);
                }
            }
            State::Stairs => self.act_stairs(&mut w),
            State::Bridge => self.act_bridge(&mut w),
            State::Tunnel => self.act_tunnel(&mut w),
            State::Drill => self.act_drill(&mut w),
            _ => {}
        }
        self.walkers[i] = w;
    }

    fn anchor_at(&self, x: i32, y: i32, me: u32) -> bool {
        self.walkers
            .iter()
            .any(|o| o.id != me && o.state == State::Blocking && o.x == x && o.y == y)
    }

    fn die(&mut self, w: &mut Walker, kind: Death) {
        w.state = State::Dead;
        w.death = Some(kind);
        self.dead += 1;
        self.events.push(Event::Died {
            id: w.id,
            x: w.x,
            y: w.y,
            kind,
        });
    }

    fn check_cell(&mut self, w: &mut Walker) {
        if self.get(w.x, w.y) == Cell::Hazard {
            self.die(w, Death::Hazard);
        } else if (w.x, w.y) == self.level.exit {
            w.state = State::Exiting;
            wait(w, EXIT);
        }
    }

    fn start_fall(&mut self, w: &mut Walker) {
        w.state = State::Falling;
        w.fall = 0;
        self.act_fall(w);
    }

    fn act_fall(&mut self, w: &mut Walker) {
        if self.solid(w.x, w.y - 1) {
            if w.fall > MAX_SAFE_FALL && !w.glider {
                self.die(w, Death::Splat);
            } else {
                w.state = State::Walking;
                if w.fall > 0 {
                    self.events.push(Event::Landed(w.id));
                }
                w.fall = 0;
                wait(w, LAND);
            }
            return;
        }
        w.y -= 1;
        w.fall += 1;
        if w.y < 0 {
            self.die(w, Death::Fell);
            return;
        }
        let p = if w.glider && w.fall > 1 { GLIDE } else { FALL };
        wait(w, p);
        self.check_cell(w);
    }

    fn act_walk(&mut self, w: &mut Walker) {
        if !self.solid(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        if self.anchor_at(nx, w.y, w.id) {
            w.dir = -w.dir;
            wait(w, WALK);
            return;
        }
        if !self.solid(nx, w.y) {
            w.x = nx;
        } else if !self.solid(nx, w.y + 1) && !self.solid(w.x, w.y + 1) {
            w.x = nx;
            w.y += 1;
        } else if w.climber {
            w.state = State::Climbing;
            wait(w, CLIMB);
            return;
        } else {
            w.dir = -w.dir;
        }
        wait(w, WALK);
        self.check_cell(w);
    }

    fn act_climb(&mut self, w: &mut Walker) {
        if self.solid(w.x, w.y + 1) {
            w.dir = -w.dir;
            w.state = State::Falling;
            w.fall = 0;
            wait(w, FALL);
            return;
        }
        let nx = w.x + w.dir;
        if self.solid(nx, w.y + 1) {
            w.y += 1;
            wait(w, CLIMB);
        } else if self.solid(nx, w.y) {
            w.x = nx;
            w.y += 1;
            w.state = State::Walking;
            wait(w, CLIMB);
        } else {
            w.state = State::Falling;
            w.fall = 0;
            wait(w, FALL);
        }
        self.check_cell(w);
    }

    fn act_stairs(&mut self, w: &mut Walker) {
        if !self.solid(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        if w.count >= BUILD_STEPS || self.solid(nx, w.y) || self.solid(nx, w.y + 1) {
            w.state = State::Walking;
            return self.act_walk(w);
        }
        self.set(nx, w.y, Cell::Brick);
        self.events.push(Event::Placed(nx, w.y));
        w.x = nx;
        w.y += 1;
        w.count += 1;
        wait(w, STAIRS);
        self.check_cell(w);
    }

    fn act_bridge(&mut self, w: &mut Walker) {
        if !self.solid(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        if w.count >= BUILD_STEPS || self.solid(nx, w.y) {
            w.state = State::Walking;
            return self.act_walk(w);
        }
        if !self.solid(nx, w.y - 1) {
            self.set(nx, w.y - 1, Cell::Brick);
            self.events.push(Event::Placed(nx, w.y - 1));
        }
        w.x = nx;
        w.count += 1;
        wait(w, BRIDGE);
        self.check_cell(w);
    }

    fn act_tunnel(&mut self, w: &mut Walker) {
        if !self.solid(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        let c = self.get(nx, w.y);
        if c.diggable() {
            self.set(nx, w.y, Cell::Air);
            self.events.push(Event::Dug(nx, w.y));
            w.x = nx;
            w.dug = true;
            w.count = 0;
            wait(w, TUNNEL);
            self.check_cell(w);
        } else if c == Cell::Steel || w.dug || w.count >= 3 {
            w.state = State::Walking;
            self.act_walk(w);
        } else {
            w.count += 1;
            w.x = nx;
            wait(w, WALK);
            self.check_cell(w);
        }
    }

    fn act_drill(&mut self, w: &mut Walker) {
        let b = self.get(w.x, w.y - 1);
        if b.diggable() {
            self.set(w.x, w.y - 1, Cell::Air);
            self.events.push(Event::Dug(w.x, w.y - 1));
            w.y -= 1;
            wait(w, DRILL);
            self.check_cell(w);
        } else if b == Cell::Steel && w.y > 0 {
            w.state = State::Walking;
            wait(w, WALK);
        } else {
            self.start_fall(w);
        }
    }

    fn explode(&mut self, w: &mut Walker) {
        let (cx, cy) = (w.x, w.y);
        for dy in -2..=3 {
            for dx in -3..=3 {
                let fx = dx as f32;
                let fy = dy as f32 - 0.5;
                if fx * fx + fy * fy <= 4.5 && self.get(cx + dx, cy + dy).diggable() {
                    self.set(cx + dx, cy + dy, Cell::Air);
                }
            }
        }
        self.events.push(Event::Exploded(cx, cy));
        self.die(w, Death::Burst);
    }

    pub fn can_assign(&self, i: usize, skill: Skill) -> bool {
        if self.skills[skill.index()] == 0 {
            return false;
        }
        let Some(w) = self.walkers.get(i) else {
            return false;
        };
        if !w.active() || w.state == State::Exiting {
            return false;
        }
        use State::*;
        let grounded = self.solid(w.x, w.y - 1);
        match skill {
            Skill::Climb => !w.climber,
            Skill::Glide => !w.glider,
            Skill::Burst => w.burst.is_none(),
            Skill::Block => {
                grounded && matches!(w.state, Walking | Stairs | Bridge | Tunnel | Drill)
            }
            Skill::Stairs | Skill::Bridge => {
                grounded && matches!(w.state, Walking | Stairs | Bridge | Tunnel | Drill)
            }
            Skill::Tunnel => grounded && matches!(w.state, Walking | Stairs | Bridge | Drill),
            Skill::Drill => grounded && matches!(w.state, Walking | Stairs | Bridge | Tunnel),
        }
    }

    pub fn assign(&mut self, i: usize, skill: Skill) -> bool {
        if !self.can_assign(i, skill) {
            return false;
        }
        self.skills[skill.index()] -= 1;
        let w = &mut self.walkers[i];
        // Start ground work promptly: finish the current step faster instead of waiting it out.
        let ground = matches!(
            skill,
            Skill::Block | Skill::Stairs | Skill::Bridge | Skill::Tunnel | Skill::Drill
        );
        if ground && w.state == State::Walking && w.wait > 2 {
            w.period = (3 * w.period / (w.wait + 1)).max(3);
            w.wait = 2;
        }
        match skill {
            Skill::Climb => w.climber = true,
            Skill::Glide => w.glider = true,
            Skill::Burst => w.burst = Some(BURST_TICKS),
            Skill::Block => w.state = State::Blocking,
            Skill::Stairs => {
                w.state = State::Stairs;
                w.count = 0;
            }
            Skill::Bridge => {
                w.state = State::Bridge;
                w.count = 0;
            }
            Skill::Tunnel => {
                w.state = State::Tunnel;
                w.count = 0;
                w.dug = false;
            }
            Skill::Drill => w.state = State::Drill,
        }
        let id = w.id;
        self.events.push(Event::Assigned { id, skill });
        true
    }
}

fn wait(w: &mut Walker, p: u32) {
    w.period = p;
    w.wait = p - 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::all_levels;

    #[test]
    fn can_assign_out_of_bounds_returns_false() {
        let levels = all_levels();
        let mut sim = Sim::new(&levels[0][1]);
        assert!(!sim.can_assign(0, Skill::Bridge));
        assert!(!sim.can_assign(999, Skill::Bridge));
        assert!(!sim.assign(999, Skill::Bridge));
    }

    #[test]
    fn set_rate_clamps_safely_even_with_extreme_level_rate() {
        let levels = all_levels();
        let mut lv = levels[0][0].clone();
        lv.rate = 0;
        let mut sim = Sim::new(&lv);
        sim.set_rate(-10);
        assert_eq!(sim.rate, 1);
        sim.set_rate(150);
        assert_eq!(sim.rate, 99);

        lv.rate = 120;
        let mut sim_high = Sim::new(&lv);
        sim_high.set_rate(50);
        assert_eq!(sim_high.rate, 99);
        sim_high.set_rate(200);
        assert_eq!(sim_high.rate, 99);
    }
}
