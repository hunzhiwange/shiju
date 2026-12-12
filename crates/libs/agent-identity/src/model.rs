use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AieosIdentity {
    #[serde(default)]
    pub identity: Option<IdentitySection>,

    #[serde(default)]
    pub psychology: Option<PsychologySection>,

    #[serde(default)]
    pub linguistics: Option<LinguisticsSection>,

    #[serde(default)]
    pub motivations: Option<MotivationsSection>,

    #[serde(default)]
    pub capabilities: Option<CapabilitiesSection>,

    #[serde(default)]
    pub physicality: Option<PhysicalitySection>,

    #[serde(default)]
    pub history: Option<HistorySection>,

    #[serde(default)]
    pub interests: Option<InterestsSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IdentitySection {
    #[serde(default)]
    pub names: Option<Names>,

    #[serde(default)]
    pub bio: Option<String>,

    #[serde(default)]
    pub origin: Option<String>,

    #[serde(default)]
    pub residence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Names {
    #[serde(default)]
    pub first: Option<String>,

    #[serde(default)]
    pub last: Option<String>,

    #[serde(default)]
    pub nickname: Option<String>,

    #[serde(default)]
    pub full: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PsychologySection {
    #[serde(default)]
    pub neural_matrix: Option<HashMap<String, f64>>,

    #[serde(default)]
    pub mbti: Option<String>,

    #[serde(default)]
    pub ocean: Option<OceanTraits>,

    #[serde(default)]
    pub moral_compass: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OceanTraits {
    #[serde(default)]
    pub openness: Option<f64>,

    #[serde(default)]
    pub conscientiousness: Option<f64>,

    #[serde(default)]
    pub extraversion: Option<f64>,

    #[serde(default)]
    pub agreeableness: Option<f64>,

    #[serde(default)]
    pub neuroticism: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LinguisticsSection {
    #[serde(default)]
    pub style: Option<String>,

    #[serde(default)]
    pub formality: Option<String>,

    #[serde(default)]
    pub catchphrases: Option<Vec<String>>,

    #[serde(default)]
    pub forbidden_words: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MotivationsSection {
    #[serde(default)]
    pub core_drive: Option<String>,

    #[serde(default)]
    pub short_term_goals: Option<Vec<String>>,

    #[serde(default)]
    pub long_term_goals: Option<Vec<String>>,

    #[serde(default)]
    pub fears: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CapabilitiesSection {
    #[serde(default)]
    pub skills: Option<Vec<String>>,

    #[serde(default)]
    pub tools: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PhysicalitySection {
    #[serde(default)]
    pub appearance: Option<String>,

    #[serde(default)]
    pub avatar_description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HistorySection {
    #[serde(default)]
    pub origin_story: Option<String>,

    #[serde(default)]
    pub education: Option<Vec<String>>,

    #[serde(default)]
    pub occupation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InterestsSection {
    #[serde(default)]
    pub hobbies: Option<Vec<String>>,

    #[serde(default)]
    pub favorites: Option<HashMap<String, String>>,

    #[serde(default)]
    pub lifestyle: Option<String>,
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod model_tests;
