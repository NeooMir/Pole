use std::cmp::max;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone)]
pub struct GoalField {
    pub painted: Vec<Vec<bool>>,
    pub robot_x: Option<usize>,
    pub robot_y: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct RobotField {
    pub width: usize,
    pub height: usize,
    pub robot_x: usize,
    pub robot_y: usize,
    pub start_x: usize,
    pub start_y: usize,
    pub h_walls: Vec<Vec<bool>>, // horizontal walls between rows
    pub v_walls: Vec<Vec<bool>>, // vertical walls between columns
    pub painted: Vec<Vec<bool>>, // painted cells
    pub initial_painted: Vec<Vec<bool>>, // snapshot for reset
    pub temperature: Vec<Vec<f64>>, // cell temperatures
    pub radiation: Vec<Vec<f64>>,   // cell radiation levels
    pub trace: Vec<(usize, usize)>, // robot path
    pub crashed: bool,
    pub crash_message: Option<String>,
    // ---- loop-protection ----
    pub max_steps: usize,      // maximum allowed steps in one execution
    pub steps_executed: usize, // counter of performed steps
}

impl RobotField {
    pub fn new(width: usize, height: usize) -> Self {
        let width = max(width, 2);
        let height = max(height, 2);
        let h_walls = vec![vec![false; width]; height.saturating_sub(1)];
        let v_walls = vec![vec![false; width.saturating_sub(1)]; height];
        let painted = vec![vec![false; width]; height];
        let initial_painted = painted.clone();
        let temperature = vec![vec![0.0; width]; height];
        let radiation = vec![vec![0.0; width]; height];
        Self {
            width,
            height,
            robot_x: 0,
            robot_y: 0,
            start_x: 0,
            start_y: 0,
            h_walls,
            v_walls,
            painted,
            initial_painted,
            temperature,
            radiation,
            trace: vec![(0, 0)],
            crashed: false,
            crash_message: None,
            max_steps: 10_000, // sane default, can be changed via API
            steps_executed: 0,
        }
    }

    pub fn verify_goal(&self, goal: &GoalField) -> bool {
        // Compare painted cells
        if self.painted != goal.painted {
            return false;
        }
        // Compare robot position, if specified in the goal
        if let Some(gx) = goal.robot_x {
            if self.robot_x != gx {
                return false;
            }
        }
        if let Some(gy) = goal.robot_y {
            if self.robot_y != gy {
                return false;
            }
        }
        true
    }

    /// Resize field to *exact* dimensions. This discards the current state.
    pub fn resize(&mut self, width: usize, height: usize) {
        *self = Self::new(width, height);
    }

    /// Expand the field only if the new size is larger. Existing walls/painted cells are preserved.
    pub fn expand(&mut self, new_width: usize, new_height: usize) {
        if new_width <= self.width && new_height <= self.height {
            return; // nothing to do
        }
        let target_width = max(new_width, self.width);
        let target_height = max(new_height, self.height);
        // ---- expand horizontal walls ----
        if target_height > self.height {
            // add new rows of horizontal walls (height-1 rows exist)
            for _ in self.height - 1..target_height - 1 {
                self.h_walls.push(vec![false; target_width]);
            }
        }
        for row in &mut self.h_walls {
            if target_width > self.width {
                row.resize(target_width, false);
            }
        }
        // ---- expand vertical walls ----
        if target_height > self.height {
            for _ in self.height..target_height {
                self.v_walls.push(vec![false; target_width.saturating_sub(1)]);
            }
        }
        for row in &mut self.v_walls {
            if target_width > self.width {
                row.resize(target_width.saturating_sub(1), false);
            }
        }
        // ---- expand painted cells & cell sensors ----
        if target_height > self.height {
            for _ in self.height..target_height {
                self.painted.push(vec![false; target_width]);
                self.initial_painted.push(vec![false; target_width]);
                self.temperature.push(vec![0.0; target_width]);
                self.radiation.push(vec![0.0; target_width]);
            }
        }
        for row in &mut self.painted {
            if target_width > self.width {
                row.resize(target_width, false);
            }
        }
        for row in &mut self.initial_painted {
            if target_width > self.width {
                row.resize(target_width, false);
            }
        }
        for row in &mut self.temperature {
            if target_width > self.width {
                row.resize(target_width, 0.0);
            }
        }
        for row in &mut self.radiation {
            if target_width > self.width {
                row.resize(target_width, 0.0);
            }
        }
        self.width = target_width;
        self.height = target_height;
    }

    pub fn reset_execution(&mut self) {
        self.robot_x = self.start_x;
        self.robot_y = self.start_y;
        self.painted = self.initial_painted.clone();
        self.trace = vec![(self.robot_x, self.robot_y)];
        self.crashed = false;
        self.crash_message = None;
        self.steps_executed = 0; // reset step counter
    }

    pub fn step_back(&mut self) -> bool {
        if self.trace.len() > 1 {
            self.trace.pop();
            let (px, py) = *self.trace.last().unwrap();
            self.robot_x = px;
            self.robot_y = py;
            self.crashed = false;
            self.crash_message = None;
            true
        } else {
            self.robot_x = self.start_x;
            self.robot_y = self.start_y;
            self.crashed = false;
            self.crash_message = None;
            false
        }
    }

    pub fn set_start_pos(&mut self, x: usize, y: usize) {
        if x < self.width && y < self.height {
            self.start_x = x;
            self.start_y = y;
            self.reset_execution();
        }
    }

    pub fn has_wall(&self, dir: &Direction) -> bool {
        match dir {
            Direction::Up => {
                if self.robot_y == 0 {
                    return true;
                }
                let wall_row = self.robot_y - 1;
                if wall_row < self.h_walls.len() && self.robot_x < self.h_walls[wall_row].len() {
                    self.h_walls[wall_row][self.robot_x]
                } else {
                    false
                }
            }
            Direction::Down => {
                if self.robot_y + 1 >= self.height {
                    return true;
                }
                let wall_row = self.robot_y;
                if wall_row < self.h_walls.len() && self.robot_x < self.h_walls[wall_row].len() {
                    self.h_walls[wall_row][self.robot_x]
                } else {
                    false
                }
            }
            Direction::Left => {
                if self.robot_x == 0 {
                    return true;
                }
                let wall_col = self.robot_x - 1;
                if self.robot_y < self.v_walls.len() && wall_col < self.v_walls[self.robot_y].len() {
                    self.v_walls[self.robot_y][wall_col]
                } else {
                    false
                }
            }
            Direction::Right => {
                if self.robot_x + 1 >= self.width {
                    return true;
                }
                let wall_col = self.robot_x;
                if self.robot_y < self.v_walls.len() && wall_col < self.v_walls[self.robot_y].len() {
                    self.v_walls[self.robot_y][wall_col]
                } else {
                    false
                }
            }
        }
    }

    /// Move robot one step. Returns Err if robot crashed or step limit exceeded.
    pub fn move_robot(&mut self, dir: &Direction) -> Result<(), String> {
        if self.crashed {
            return Err("Робот уже разбит!".to_string());
        }
        // ---- loop-protection ----
        if self.steps_executed >= self.max_steps {
            self.crashed = true;
            self.crash_message = Some("Превышено максимальное количество шагов".to_string());
            return Err("Превышено максимальное количество шагов".to_string());
        }
        if self.has_wall(dir) {
            self.crashed = true;
            let msg = format!("Робот врезался в стену при движении {:?}", dir);
            self.crash_message = Some(msg.clone());
            return Err(msg);
        }
        match dir {
            Direction::Up => {
                if self.robot_y > 0 {
                    self.robot_y -= 1;
                }
            }
            Direction::Down => {
                if self.robot_y + 1 < self.height {
                    self.robot_y += 1;
                }
            }
            Direction::Left => {
                if self.robot_x > 0 {
                    self.robot_x -= 1;
                }
            }
            Direction::Right => {
                if self.robot_x + 1 < self.width {
                    self.robot_x += 1;
                }
            }
        }
        self.trace.push((self.robot_x, self.robot_y));
        self.steps_executed += 1;
        Ok(())
    }

    pub fn paint_cell(&mut self) {
        if self.robot_y < self.height && self.robot_x < self.width {
            self.painted[self.robot_y][self.robot_x] = true;
        }
    }

    pub fn is_painted(&self) -> bool {
        if self.robot_y < self.height && self.robot_x < self.width {
            self.painted[self.robot_y][self.robot_x]
        } else {
            false
        }
    }

    pub fn get_temperature(&self) -> f64 {
        if self.robot_y < self.temperature.len() && self.robot_x < self.temperature[self.robot_y].len() {
            self.temperature[self.robot_y][self.robot_x]
        } else {
            0.0
        }
    }

    pub fn get_radiation(&self) -> f64 {
        if self.robot_y < self.radiation.len() && self.robot_x < self.radiation[self.robot_y].len() {
            self.radiation[self.robot_y][self.robot_x]
        } else {
            0.0
        }
    }

    pub fn toggle_h_wall(&mut self, row: usize, col: usize) {
        if row < self.h_walls.len() && col < self.h_walls[row].len() {
            self.h_walls[row][col] = !self.h_walls[row][col];
        }
    }

    pub fn toggle_v_wall(&mut self, row: usize, col: usize) {
        if row < self.v_walls.len() && col < self.v_walls[row].len() {
            self.v_walls[row][col] = !self.v_walls[row][col];
        }
    }

    pub fn toggle_paint_cell(&mut self, col: usize, row: usize) {
        if row < self.height && col < self.width {
            self.painted[row][col] = !self.painted[row][col];
            self.initial_painted[row][col] = self.painted[row][col];
        }
    }

    pub fn clear_walls(&mut self) {
        for row in self.h_walls.iter_mut() {
            for w in row.iter_mut() {
                *w = false;
            }
        }
        for row in self.v_walls.iter_mut() {
            for w in row.iter_mut() {
                *w = false;
            }
        }
    }

    pub fn clear_painted(&mut self) {
        for row in self.painted.iter_mut() {
            for cell in row.iter_mut() {
                *cell = false;
            }
        }
        self.initial_painted = self.painted.clone();
    }

    // ----- preset helpers -----
    pub fn preset_oge_corridor() -> Self {
        let mut f = Self::new(12, 8);
        f.robot_x = 1;
        f.robot_y = 4;
        f.start_x = 1;
        f.start_y = 4;
        f.trace = vec![(1, 4)];
        for c in 1..10 {
            f.h_walls[3][c] = true;
            f.h_walls[4][c] = true;
        }
        f
    }

    pub fn preset_stairs() -> Self {
        let mut f = Self::new(10, 10);
        f.robot_x = 1;
        f.robot_y = 8;
        f.start_x = 1;
        f.start_y = 8;
        f.trace = vec![(1, 8)];
        for i in 0..4 {
            let col = 2 + i * 2;
            let row = 7 - i * 2;
            f.v_walls[row][col - 1] = true;
            f.h_walls[row - 1][col] = true;
        }
        f
    }

    pub fn preset_maze() -> Self {
        let mut f = Self::new(8, 8);
        f.robot_x = 0;
        f.robot_y = 0;
        f.start_x = 0;
        f.start_y = 0;
        f.trace = vec![(0, 0)];
        f.h_walls[0][0] = true;
        f.v_walls[1][0] = true;
        f.h_walls[2][1] = true;
        f.v_walls[0][2] = true;
        f.h_walls[1][3] = true;
        f.v_walls[3][2] = true;
        f.h_walls[4][3] = true;
        f.v_walls[5][4] = true;
        f
    }
}
