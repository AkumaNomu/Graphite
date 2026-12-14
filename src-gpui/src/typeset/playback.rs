use serde::{Deserialize, Serialize};

pub const MAX_TRACE_STEPS: usize = 5_000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TraceStep {
    pub step: usize,
    pub label: String,
    #[serde(default)]
    pub array: Vec<f64>,
    #[serde(default)]
    pub highlights: Vec<usize>,
    #[serde(default)]
    pub sorted: Vec<usize>,
    #[serde(default)]
    pub line_index: Option<usize>,
    #[serde(default)]
    pub variables: Vec<(String, String)>,
    #[serde(default)]
    pub graph_states: Vec<(String, String)>,
    #[serde(default)]
    pub dp_row: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TracePlayer {
    pub origin: String,
    pub title: String,
    pub pseudocode: Vec<String>,
    pub steps: Vec<TraceStep>,
    pub current_index: usize,
    pub speed: f32,
    pub playing: bool,
}

impl TracePlayer {
    pub fn new(origin: String, title: String, mut steps: Vec<TraceStep>) -> Self {
        steps.truncate(MAX_TRACE_STEPS);
        Self {
            origin,
            title,
            pseudocode: Vec::new(),
            steps,
            current_index: 0,
            speed: 1.0,
            playing: false,
        }
    }

    pub fn with_pseudocode(mut self, lines: Vec<String>) -> Self {
        self.pseudocode = lines;
        self
    }

    pub fn step_forward(&mut self) {
        if self.current_index + 1 < self.steps.len() {
            self.current_index += 1;
        } else {
            self.playing = false;
        }
    }

    pub fn step_backward(&mut self) {
        if self.current_index > 0 {
            self.current_index -= 1;
        }
    }

    pub fn reset(&mut self) {
        self.current_index = 0;
        self.playing = false;
    }

    pub fn jump_last(&mut self) {
        if !self.steps.is_empty() {
            self.current_index = self.steps.len() - 1;
        }
        self.playing = false;
    }

    pub fn cycle_speed(&mut self) {
        self.speed = match self.speed {
            s if s < 0.4 => 0.5,
            s if s < 0.9 => 1.0,
            s if s < 1.5 => 2.0,
            s if s < 3.0 => 4.0,
            _ => 0.25,
        };
    }

    pub fn current_step(&self) -> Option<&TraceStep> {
        self.steps.get(self.current_index)
    }
}
