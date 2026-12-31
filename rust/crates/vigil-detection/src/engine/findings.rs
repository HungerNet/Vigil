//! What a check found: evidence, confidence, alerts, and the lines for the log.

use super::Engine;
use crate::cpp;
use crate::evidence::{Detection, Evidence, EvidenceValue, Text, derive_envelope};
use crate::fmt;
use crate::printf::Arg;
use crate::session::{Alert, DebugLine, TimelineEvent, TimelineKind};
use vigil_formats::json::{self, Value};

impl Engine {
    /// `Engine::emit`, applied when the emitting check returns (check.rs, H11).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit(
        &mut self,
        check: usize,
        subject: i32,
        indicator: i32,
        severity: f32,
        summary: Text,
        detail: Text,
        values: Vec<EvidenceValue>,
        target: Text,
    ) {
        if !self.checks[check].base.indicator_on(&self.config, indicator) {
            return;
        }
        if !self.tracked.contains_key(&subject) {
            return;
        }
        let ri = self.record_for(subject);
        let (time_ms, tick) = (self.time_ms, self.tick);
        let base = &self.checks[check].base;
        let params = base.confidence_params(&self.config);
        let weight = base.indicator_weight(&self.config, indicator);
        let indicators = base.indicators.len();
        let c_index = base.index;
        let c_debug = base.debug(&self.config);
        let ind_id = base.indicators[indicator as usize].id;
        let (c_name, c_summary) = (base.name, base.summary);
        let known_as: Vec<_> = base.indicators.iter().map(|i| i.known_as).collect();
        let ev_id = self.session.next_evidence_id();
        let on_trial = self.only_collects(check);

        let r = self.session.player_mut(ri);
        let cr = &mut r.checks[check];
        cr.on_trial = on_trial;
        if cr.indicator_counts.len() < indicators {
            cr.indicator_counts.resize(indicators, 0);
        }
        let severity = cpp::clamp(severity, 0.0, 1.0);
        let contribution = cr.model.add(time_ms, weight, severity, indicator, &params);
        let confidence_after = cr.model.value();
        let envelope = derive_envelope(&values);
        let ev = Evidence {
            id: ev_id,
            tick,
            time_ms,
            check: c_index,
            indicator,
            weight,
            severity,
            contribution,
            confidence_after,
            summary,
            detail,
            target,
            values,
            envelope,
        };
        cr.evidence += 1;
        cr.indicator_counts[indicator as usize] += 1;
        cr.last_evidence_ms = time_ms;
        cr.peak = cpp::max(cr.peak, cr.model.value());
        r.timeline.push_back(TimelineEvent::new(
            TimelineKind::Evidence,
            time_ms,
            tick,
            c_index,
            ev.id,
            confidence_after,
            &ev.summary,
        ));
        self.session.count_evidence();
        self.film(subject, ri, &ev.target, contribution);

        if c_debug {
            let subject_name = self.tracked.get(&subject).expect("tracked").track.name().to_vec();
            let line = fmt!(
                "evidence %s sev=%.2f +%.1f → %.1f%% | %s",
                ind_id,
                severity,
                contribution,
                confidence_after,
                &ev.summary
            );
            self.debug(check, &subject_name, line);
        }

        if self.session.journal_path().is_some() {
            let r = self.session.player(ri);
            let mut j = Value::object();
            j.set("type", Value::from("evidence"));
            j.set("time", Value::Number(time_ms));
            j.set("player", Value::from(&r.name));
            j.set("uuid", Value::from(&r.uuid));
            j.set("check", Value::from(self.checks[check].base.id));
            j.set("indicator", Value::from(ind_id));
            j.set("severity", Value::Number(f64::from(severity)));
            j.set("confidence", Value::Number(f64::from(confidence_after)));
            j.set("summary", Value::from(&ev.summary));
            let mut vals = Value::object();
            for v in &ev.values {
                vals.set(&v.name, Value::Number(v.value));
            }
            j.set("values", vals);
            self.session.journal(&json::write(&j, -1));
        }

        let r = self.session.player_mut(ri);
        r.evidence.push_back(ev);
        while r.evidence.len() > 600 {
            r.evidence.pop_front();
        }

        let cr = &mut r.checks[check];
        if !on_trial && cr.model.can_detect(time_ms, &params) {
            let last = cr.model.last_detection_ms();
            cr.model.mark_detected(time_ms);
            let confidence = cr.model.value();
            let (count, distinct) = cr.model.gate(time_ms, &params);
            let window_ms = f64::from(params.window_sec) * 1000.0;
            let mut ids = Vec::new();
            let mut reasons: Vec<Text> = Vec::new();
            let mut named = None;
            for e in r.evidence.iter().rev() {
                if time_ms - e.time_ms > window_ms {
                    break;
                }
                if e.check != c_index {
                    continue;
                }
                ids.push(e.id);
                // What has a name of its own is in the title, and its reason comes first. (What the last alert told of is not news.)
                let name = usize::try_from(e.indicator).ok().and_then(|i| known_as.get(i).copied().flatten());
                if let (None, Some(name)) = (named, name)
                    && e.time_ms > last
                {
                    named = Some(name);
                    reasons.insert(0, e.summary.clone());
                    reasons.truncate(4);
                } else if reasons.len() < 4 {
                    reasons.push(e.summary.clone());
                }
            }
            let title = match named {
                Some(name) => format!("{c_name} ({name})").into_bytes(),
                None => c_name.as_bytes().to_vec(),
            };
            let summary_text = cpp::cat(&[
                &title,
                " \u{B7} ".as_bytes(),
                &fmt!("%.0f%%", confidence),
                " \u{B7} ".as_bytes(),
                &fmt!("%d observations, %d indicator%s", count, distinct, if distinct == 1 { "" } else { "s" }),
            ]);
            r.checks[check].detections += 1;
            let det_id = self.session.next_detection_id();
            self.session.count_detection();
            let r = self.session.player_mut(ri);
            let d = Detection {
                id: det_id,
                tick,
                time_ms,
                check: c_index,
                confidence,
                evidence_count: count,
                distinct_indicators: distinct,
                evidence: ids,
                summary: summary_text,
            };
            r.timeline.push_back(TimelineEvent::new(
                TimelineKind::Detection,
                time_ms,
                tick,
                c_index,
                d.id,
                d.confidence,
                &d.summary,
            ));
            r.detections.push(d);
            self.alert_seq += 1;
            let a = Alert {
                seq: self.alert_seq,
                time_ms,
                player_key: r.key.clone(),
                name: r.name.clone(),
                check: c_index,
                title,
                confidence,
                summary: reasons.first().cloned().unwrap_or_else(|| c_summary.as_bytes().to_vec()),
                reasons,
            };
            let (name, uuid, alert_summary) = (r.name.clone(), r.uuid.clone(), a.summary.clone());
            self.alerts.push_back(a);
            while self.alerts.len() > 64 {
                self.alerts.pop_front();
            }
            let c_id = self.checks[check].base.id;
            self.log_line(
                "DETECTION %s %s %.0f%% (%d evidence, %d indicators) \u{2014} %s",
                &[
                    Arg::S(&name),
                    Arg::S(c_id.as_bytes()),
                    Arg::from(confidence),
                    Arg::from(count),
                    Arg::from(distinct),
                    Arg::S(&alert_summary),
                ],
            );
            if self.session.journal_path().is_some() {
                let mut j = Value::object();
                j.set("type", Value::from("detection"));
                j.set("time", Value::Number(time_ms));
                j.set("player", Value::from(&name));
                j.set("uuid", Value::from(&uuid));
                j.set("check", Value::from(c_id));
                j.set("confidence", Value::Number(f64::from(confidence)));
                j.set("evidence", Value::from(count));
                self.session.journal(&json::write(&j, -1));
            }
        }
        self.session.bump();
    }

    /// `Engine::debug`.
    pub(super) fn debug(&mut self, check: usize, player: &[u8], line: Text) {
        if !self.checks[check].base.debug(&self.config) {
            return;
        }
        self.debug_log.push_back(DebugLine {
            time_ms: self.time_ms,
            tick: self.tick,
            check: self.checks[check].base.index,
            player: player.to_vec(),
            text: line,
        });
        while self.debug_log.len() > 2000 {
            self.debug_log.pop_front();
        }
        if self.log.0.is_some() {
            let id = self.checks[check].base.id;
            let text = self.debug_log.back().expect("just pushed").text.clone();
            self.log_line("[%s] %s: %s", &[Arg::S(id.as_bytes()), Arg::S(player), Arg::S(&text)]);
        }
    }
}
