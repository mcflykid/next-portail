//! Les grandeurs viennent de la projection publique active. La base conserve
//! la série quotidienne. Une fiche ne reçoit que des variations datées.
use crate::{
    Result,
    state::{Measure, Metric, State},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DAY: i64 = 86_400;

// La date de collecte du CPU ne prouve pas l'heure du relevé thermique.
pub(crate) fn temperature_stamp(system: &Value, value: f64) -> Option<i64> {
    let point = system["temperatures"].as_array()?.last()?;
    ((point[1].as_f64()? - value).abs() <= 0.55).then(|| point[0].as_i64())?
}

struct Daily {
    day: i64,
    points: Vec<(i64, f64)>,
}

#[derive(Default)]
pub(crate) struct History {
    by_metric: BTreeMap<&'static str, Daily>,
}

fn label(metric: Metric) -> &'static str {
    match metric {
        Metric::LocalFree => "local_free",
        Metric::HostFree => "host_free",
        Metric::PortalFree => "portal_free",
        Metric::NasFree => "nas_free",
        _ => metric.name(),
    }
}

impl History {
    pub fn project(
        &mut self,
        state: &State,
        public: &mut Value,
        samples: &[Measure],
    ) -> Result<Value> {
        let now = crate::int(&public["timestamp"])?;
        let mut input = json!({});
        let mut latest: BTreeMap<&str, &Measure> = BTreeMap::new();
        // La semaine électrique contient sept jours. Seul le dernier jour
        // réellement reçu est comparé aux jours équivalents de la base.
        for m in samples {
            if (1..=now).contains(&m.at) && m.metric.accepts(m.value) {
                let item = latest.entry(label(m.metric)).or_insert(m);
                if item.at < m.at {
                    *item = m;
                }
            }
        }
        self.by_metric.retain(|name, _| latest.contains_key(name));
        for (name, m) in latest {
            let day = m.at.div_euclid(DAY);
            // Les points antérieurs au jour observé ne sont plus écrits par
            // le collecteur. À la rotation de jour, relire les dates réelles.
            if self.by_metric.get(name).is_none_or(|v| v.day != day) {
                let points = state.history(m.metric, m.at)?;
                self.by_metric.insert(name, Daily { day, points });
            }
            let series = &self.by_metric[name].points;
            let mut deltas = json!({});
            for (period, days) in [("week", 7), ("month", 30), ("year", 365)] {
                let target = m.at - days * DAY;
                if let Some(&(stamp, before)) = series
                    .iter()
                    .min_by_key(|(stamp, _)| stamp.abs_diff(target))
                    .filter(|(stamp, _)| stamp.abs_diff(target) <= DAY as u64 / 2 && *stamp < m.at)
                {
                    let delta = m.value - before;
                    if !delta.is_finite() {
                        continue;
                    }
                    deltas[period] = json!({"at":stamp,"delta":delta});
                    // Le rapport voit la même observation à sept jours que la
                    // fiche de stockage, sans publier un tableau de relevés.
                    if period == "week"
                        && matches!(
                            m.metric,
                            Metric::HostFree
                                | Metric::LocalFree
                                | Metric::PortalFree
                                | Metric::NasFree
                        )
                    {
                        input[name] = json!([[stamp, before]]);
                    }
                }
            }
            if deltas.as_object().is_some_and(|o| !o.is_empty()) {
                deltas["at"] = json!(m.at);
                public["comparisons"][name] = deltas;
            }
            if m.metric == Metric::Ram {
                let recent = series
                    .iter()
                    .filter(|(t, _)| (DAY / 2..=7 * DAY + DAY / 2).contains(&(m.at - *t)))
                    .collect::<Vec<_>>();
                if recent.len() >= 3 {
                    input[name] = json!(recent);
                }
            }
        }
        Ok(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Metric::*;
    const AT: i64 = 1_800_000_000;
    fn setup(values: &[(Metric, i64, f64)]) -> (tempfile::TempDir, State) {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path(), true).unwrap();
        let points = values
            .iter()
            .map(|&(metric, at, value)| Measure { metric, at, value })
            .collect::<Vec<_>>();
        state
            .checkpoint(b"valid", &json!({"timestamp":AT}), dir.path(), &[], &points)
            .unwrap();
        (dir, state)
    }
    fn value(metric: Metric, value: f64) -> Measure {
        Measure {
            metric,
            at: AT,
            value,
        }
    }

    #[test]
    fn only_differences_at_known_periods_are_public() {
        let (_dir, state) = setup(&[
            (Cpu, AT - 7 * DAY, 11.),
            (Cpu, AT - 30 * DAY, 24.),
            (Cpu, AT - 365 * DAY, 9.),
            (Cpu, AT - 366 * DAY, 70.),
            (Ram, AT - 7 * DAY, 23.),
            (HostFree, AT - 7 * DAY, 55.),
        ]);
        let mut public = json!({"timestamp":AT});
        let mut history = History::default();
        let input = history
            .project(
                &state,
                &mut public,
                &[value(Cpu, 13.), value(HostFree, 20.)],
            )
            .unwrap();
        assert_eq!(
            public["comparisons"]["cpu"],
            json!({
            "at":AT,"week":{"at":AT-7*DAY,"delta":2.0},
            "month":{"at":AT-30*DAY,"delta":-11.0},"year":{"at":AT-365*DAY,"delta":4.0}})
        );
        assert_eq!(public["comparisons"]["host_free"]["week"]["delta"], -35.);
        assert_eq!(input["host_free"], json!([[AT - 7 * DAY, 55.0]]));
        assert!(public.get("history").is_none());
        assert!(public["comparisons"].get("ram").is_none());
        assert!(input.get("ram").is_none());
        let mut removed = json!({"timestamp":AT});
        assert_eq!(
            history.project(&state, &mut removed, &[]).unwrap(),
            json!({})
        );
        assert!(removed.get("comparisons").is_none());
    }

    #[test]
    fn no_estimate_from_missing_old_future_or_distant_data() {
        let (_dir, state) = setup(&[
            (Temperature, AT - 6 * DAY, 83.),
            (PortalFree, AT - 17 * DAY, 100.),
            (Ram, AT - 12, 54.),
            (Down, AT - 7 * DAY, 770.),
            (Energy, AT - 8 * DAY, 130.),
        ]);
        let mut history = History::default();
        let mut public = json!({"timestamp":AT});
        let old = Measure {
            metric: Down,
            at: AT + 5,
            value: 1000.,
        };
        let samples = [
            old,
            value(Temperature, 81.),
            value(PortalFree, 66.),
            value(Ram, 50.),
        ];
        history.project(&state, &mut public, &samples).unwrap();
        assert!(public.get("comparisons").is_none());
        let series = [
            Measure {
                metric: Energy,
                at: AT - DAY,
                value: 100.,
            },
            Measure {
                metric: Energy,
                at: AT - 2 * DAY,
                value: 900.,
            },
        ];
        history.project(&state, &mut public, &series).unwrap();
        assert_eq!(
            public["comparisons"],
            json!({"energy":{"at":AT-DAY,"week":{"at":AT-8*DAY,"delta":-30.0}}})
        );
    }

    #[test]
    fn seven_days_of_memory_samples_inform_the_report_without_an_export() {
        let (_dir, state) = setup(&[
            (Ram, AT - 365 * DAY, 27.),
            (Ram, AT - 8 * DAY, 33.),
            (Ram, AT - 5 * DAY, 31.),
            (Ram, AT - 4 * DAY, 39.),
            (Ram, AT - 2 * DAY, 45.),
            (Ram, AT - 2, 41.),
        ]);
        let mut public = json!({"timestamp":AT});
        let input = History::default()
            .project(&state, &mut public, &[value(Ram, 50.)])
            .unwrap();
        assert_eq!(
            input["ram"],
            json!([
                [AT - 5 * DAY, 31.0],
                [AT - 4 * DAY, 39.0],
                [AT - 2 * DAY, 45.0]
            ])
        );
        assert_eq!(
            public["comparisons"]["ram"],
            json!({"at":AT,"year":{"at":AT-365*DAY,"delta":23.0}})
        );
        assert!(!public.to_string().contains("39.0"));
    }

    #[test]
    fn all_metric_names_and_scales_are_distinct() {
        let metrics = [
            (Cpu, "cpu"),
            (Ram, "ram"),
            (Temperature, "temperature"),
            (LocalFree, "local_free"),
            (PortalFree, "portal_free"),
            (HostFree, "host_free"),
            (Down, "down"),
            (Up, "up"),
            (Energy, "energy"),
            (NasFree, "nas_free"),
        ];
        let saved = metrics
            .iter()
            .map(|(metric, _)| (*metric, AT - 7 * DAY, 13.))
            .collect::<Vec<_>>();
        let (_dir, state) = setup(&saved);
        let samples = metrics
            .iter()
            .enumerate()
            .map(|(i, (metric, _))| value(*metric, 15. + i as f64))
            .collect::<Vec<_>>();
        let mut public = json!({"timestamp":AT});
        History::default()
            .project(&state, &mut public, &samples)
            .unwrap();
        for (i, (_, key)) in metrics.iter().enumerate() {
            assert_eq!(
                public["comparisons"][key]["week"]["delta"],
                2. + i as f64,
                "{key}"
            );
        }
    }
}

#[cfg(test)]
#[test]
fn the_temperature_clock_and_a_zero_observation_are_independent() {
    let source = |points: Value| {
        crate::runtime::measures(&json!({"timestamp":1000,
        "system":{"cpu":0,"temp":44,"temperatures":points},"observed":{"system":1000}}))
    };
    for (points, at) in [
        (json!([[980, 44.1]]), Some(980)),
        (json!([[980, 70]]), None),
        (json!([[804, 44]]), None),
        (json!([[1001, 44]]), None),
        (json!([]), None),
    ] {
        let series = source(points);
        let sample = series.iter().find(|m| m.metric == Metric::Temperature);
        assert_eq!(sample.map(|m| m.at), at);
        assert!(
            series
                .iter()
                .any(|m| m.metric == Metric::Cpu && m.value == 0.)
        );
    }
}

#[cfg(test)]
#[test]
fn yearly_electricity_refers_to_the_last_meter_day_even_after_an_idle_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    let zone = crate::config::timezone();
    let noon = |date: &str| {
        zone.to_timestamp(crate::parse_day(date).unwrap().at(12, 0, 0, 0))
            .unwrap()
            .as_second()
    };
    let now = noon("2026-12-30");
    let end = noon("2026-12-29");
    let samples = ["2026-12-22", "2026-11-29", "2025-12-29"].map(|d| Measure {
        metric: Metric::Energy,
        at: noon(d),
        value: 17.,
    });
    state
        .checkpoint(
            b"valid",
            &json!({"timestamp":end}),
            dir.path(),
            &[],
            &samples,
        )
        .unwrap();
    let mut p = json!({"timestamp":now,"observed":{"myelectricaldata":now},
        "myelectricaldata":{"end":"2026-12-29","days":[12,13,14,15,16,17,18],"previous":105}});
    let measures = crate::runtime::measures(&p);
    assert_eq!(measures.len(), 7);
    assert_eq!(measures[0].at, end);
    for incoming in [&[][..], &measures[..]] {
        state
            .checkpoint(
                b"current",
                &json!({"timestamp":now}),
                dir.path(),
                &[],
                incoming,
            )
            .unwrap();
        let mut current = p.clone();
        History::default()
            .project(&state, &mut current, &measures)
            .unwrap();
        let entry = &current["comparisons"]["energy"];
        assert_eq!(entry["at"], end);
        for key in ["week", "month", "year"] {
            assert_eq!(entry[key]["delta"], 1., "{key}");
        }
    }
    p["myelectricaldata"]["end"] = json!("2026-12-31");
    assert!(crate::runtime::measures(&p).is_empty());
}
