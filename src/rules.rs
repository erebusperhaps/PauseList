use super::*;
impl Ui {
    pub fn height(&self) -> i32 {
        if self.tab != 0 || self.picker != 0 {
            606
        } else if self.editing {
            352
        } else {
            260 + 54
                * self
                    .cfg
                    .profiles
                    .iter()
                    .filter(|p| !p.trigger.is_empty())
                    .count()
                    .min(6)
                    .max(1) as i32
        }
    }
    fn caption(&self, rule: &Profile) -> String {
        let mut names = vec![self.name(&rule.trigger)];
        names.extend(rule.extra.iter().map(|k| self.name(k)));
        names.join(if rule.and { " + " } else { " / " })
    }
    fn target_list(&self, r: &Profile) -> String {
        let mut names: Vec<_> = r.allowed().iter().map(|k| self.name(k)).collect();
        names.sort();
        names.join(", ")
    }
    unsafe fn switch(&self, d: HDC, x: i32, y: i32, on: bool) {
        let t = &self.cfg.theme;
        self.round(
            d,
            x,
            y,
            44,
            24,
            12,
            if on {
                t.accent
            } else {
                mix(t.bg, self.muted(), 45)
            },
        );
        self.round(
            d,
            x + if on { 23 } else { 3 },
            y + 3,
            18,
            18,
            9,
            if on { t.bg } else { self.muted() },
        );
    }
    pub unsafe fn update_layout(&self) {
        self.resize();
        for (i, e) in self.edit.iter().enumerate() {
            ShowWindow(
                *e,
                if self.tab == 0 && self.picker == i + 1 {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
        }
        InvalidateRect(self.h, null(), 0);
    }
    pub unsafe fn checklist(&self, d: HDC) {
        let t = &self.cfg.theme;
        let h = self.height();
        let muted = self.muted();
        let line = mix(t.bg, muted, 24);
        self.brand(d);
        self.fill(d, 0, 58, 804, 1, line);
        if self.picker != 0 {
            self.pick_draw(d);
            return;
        }
        self.button(d, 681, 12, 99, "Settings", false);
        self.round(
            d,
            535,
            14,
            132,
            30,
            15,
            if self.watch {
                t.selected
            } else {
                self.surface()
            },
        );
        self.round(
            d,
            550,
            25,
            8,
            8,
            4,
            if self.watch { t.accent } else { muted },
        );
        self.text(
            d,
            567,
            17,
            97,
            if !self.watch {
                "Paused"
            } else if self.cfg.test {
                "Test mode"
            } else if self.engine.active {
                "Active"
            } else {
                "Watching"
            },
            1,
            t.text,
        );
        let ink = if t.text == RED { 0xe7e7ff } else { t.text };
        self.fill(d, 0, h - 66, 804, 1, line);
        if !self.editing {
            for (x, s) in [
                (31, "If this app is open"),
                (293, "Close these apps"),
                (712, "Enabled"),
            ] {
                self.text(d, x, 74, 190, s, 1, t.text);
            }
            let mut count = 0;
            for (n, p) in self
                .cfg
                .profiles
                .iter()
                .filter(|p| !p.trigger.is_empty())
                .skip(self.home_offset)
                .take(6)
                .enumerate()
            {
                let y = 111 + n as i32 * 54;
                count += 1;
                if self.over(20, y, 760, 54) {
                    self.round(d, 20, y, 764, 53, 9, self.surface())
                } else {
                    self.fill(d, 30, y, 744, 1, line)
                }
                let off = if self.cfg.icons {
                    self.icon(d, 31, y + 17, &p.trigger);
                    27
                } else {
                    0
                };
                self.text(d, 31 + off, y + 15, 246 - off, &self.caption(p), 1, ink);
                self.text(d, 293, y + 15, 368, &self.target_list(p), 1, muted);
                self.text(d, 672, y + 10, 32, "›", 2, t.accent);
                self.switch(d, 722, y + 15, p.enabled);
            }
            if count == 0 {
                self.centered(
                    d,
                    24,
                    111,
                    756,
                    54,
                    "Choose an app to create your first rule.",
                    1,
                    muted,
                );
            }
            if self.cfg.profiles.len() > 6 {
                self.round(
                    d,
                    789,
                    111 + 284 * self.home_offset as i32 / (self.cfg.profiles.len() - 6) as i32,
                    3,
                    40,
                    2,
                    muted,
                );
            }
            self.round(d, 25, h - 125, 754, 43, 9, t.selected);
            self.centered(
                d,
                25,
                h - 125,
                754,
                43,
                "+   Add a new profile",
                1,
                t.accent,
            );
            let enabled = self.cfg.profiles.iter().filter(|r| r.ready()).count();
            let summary = if self.watch && (self.engine.active || !self.engine.pending.is_empty()) {
                self.status.clone()
            } else if !self.engine.pending.is_empty() && !self.watch {
                "Restore incomplete. Check the activity log.".into()
            } else {
                format!(
                    "{enabled} of {} rules enabled",
                    self.cfg
                        .profiles
                        .iter()
                        .filter(|r| !r.trigger.is_empty())
                        .count()
                )
            };
            self.text(d, 28, h - 45, 435, &summary, 1, muted);
            if self.watch && !self.engine.remaining.is_empty() {
                self.button(d, 525, h - 50, 86, "Review", true);
            }
            self.button(
                d,
                621,
                h - 50,
                159,
                if self.watch {
                    "Pause watching"
                } else {
                    "Start watching"
                },
                !self.watch && enabled > 0,
            );
        } else {
            let p = &self.draft;
            self.button(d, 25, 74, 117, "‹   All apps", false);
            self.text(d, 638, 79, 80, "Enabled", 1, muted);
            self.switch(d, 722, 79, p.enabled);
            for (x, s) in [
                (25, "If this app is open"),
                (291, "Close these apps"),
                (564, "When it closes"),
            ] {
                self.text(d, x, 130, 213, s, 1, t.text);
            }
            let title = if p.trigger.is_empty() {
                "Choose an app".into()
            } else {
                self.caption(p)
            };
            let target = if p.targets.is_empty() {
                "Choose apps".into()
            } else {
                format!("{} selected", p.allowed().len())
            };
            for (x, name) in [(25, title), (291, target)] {
                self.round(d, x, 166, 225, 47, 10, self.surface());
                self.text(d, x + 13, 177, 177, &name, 1, ink);
                self.text(d, x + 197, 176, 26, "▾", 1, muted);
                self.text(d, x + 234, 171, 30, "→", 2, t.accent);
            }
            self.text(d, 564, 177, 217, "Reopen what closed", 1, ink);
            self.text(
                d,
                25,
                223,
                236,
                if p.trigger.is_empty() {
                    "Choose a trigger"
                } else if self.live.triggered(&p.trigger) {
                    "Currently open"
                } else {
                    "Currently closed"
                },
                0,
                muted,
            );
            self.text(d, 291, 223, 250, &self.target_list(p), 0, muted);
            self.text(d, 564, 223, 216, "Only apps PauseList closed.", 0, muted);
            self.button(d, 25, 302, 105, "Test rule", false);
            if !self.new_rule {
                self.button(d, 142, 302, 111, "Delete rule", false);
            }
            self.button(d, 553, 302, 96, "Cancel", false);
            self.button(
                d,
                659,
                302,
                120,
                "Save rule",
                !p.trigger.is_empty() && !p.allowed().is_empty(),
            );
        }
    }
    unsafe fn pick_draw(&self, d: HDC) {
        let i = self.picker - 1;
        let t = &self.cfg.theme;
        let muted = self.muted();
        self.text(
            d,
            25,
            78,
            420,
            if i == 0 {
                "If this app is open"
            } else {
                "Close these apps"
            },
            2,
            t.text,
        );
        self.button(d, 630, 77, 148, "Browse .exe", false);
        self.round(d, 26, 128, 458, 38, 8, self.surface());
        self.button(
            d,
            498,
            130,
            128,
            if self.running[i] {
                "Running"
            } else if i == 1 && self.only {
                "Selected"
            } else {
                "All apps  ▾"
            },
            false,
        );
        self.button(d, 637, 130, 142, "Refresh", false);
        let rows = self.rows(i);
        for (j, &idx) in rows.iter().skip(self.offset[i]).take(COUNT).enumerate() {
            let (name, key) = &self.items[idx];
            let y = START + j as i32 * ROW;
            let checked = if i == 0 {
                self.draft.trigger == *key || self.draft.extra.contains(key)
            } else {
                self.draft.targets.contains(key)
            };
            if checked || self.over(25, y, 753, ROW) {
                self.round(
                    d,
                    25,
                    y + 1,
                    753,
                    ROW - 2,
                    8,
                    if checked { t.selected } else { self.surface() },
                );
            }
            self.round(
                d,
                40,
                y + 13,
                18,
                18,
                if i == 0 { 9 } else { 5 },
                if checked { t.accent } else { muted },
            );
            if checked {
                self.centered(d, 40, y + 13, 18, 18, "✓", 0, t.bg)
            } else {
                self.round(d, 42, y + 15, 14, 14, if i == 0 { 7 } else { 3 }, t.bg);
            }
            let off = if self.cfg.icons {
                self.icon(d, 74, y + 13, key);
                28
            } else {
                0
            };
            self.text(d, 75 + off, y + 10, 439 - off, name, 1, t.text);
            self.text(
                d,
                530,
                y + 10,
                180,
                if self.draft.exclusions.contains(key) {
                    "Excluded"
                } else if self.draft.force.contains(key) {
                    "Force close"
                } else if name_only(key) {
                    "Trigger only"
                } else if self.live.triggered(key) {
                    "Running"
                } else {
                    ""
                },
                1,
                muted,
            );
            self.centered(d, 718, y, 55, ROW, "•••", 1, t.text);
        }
        if rows.len() > COUNT {
            let len = ROW * COUNT as i32;
            let thumb = (len * COUNT as i32 / rows.len() as i32).max(18);
            self.round(
                d,
                788,
                START
                    + (len - thumb) * self.offset[i].min(rows.len() - COUNT) as i32
                        / (rows.len() - COUNT) as i32,
                3,
                thumb,
                2,
                muted,
            );
        }
        if rows.is_empty() {
            self.centered(
                d,
                30,
                270,
                740,
                42,
                if self.loaded {
                    "No matching apps"
                } else {
                    "Finding apps…"
                },
                1,
                muted,
            )
        }
        self.text(
            d,
            26,
            561,
            430,
            &format!(
                "{} apps   ·   {} selected",
                rows.len(),
                self.draft.allowed().len()
            ),
            1,
            muted,
        );
        self.button(d, 544, 556, 106, "Cancel", false);
        self.button(d, 662, 556, 115, "Done", true);
    }
    unsafe fn picker_done(&mut self, cancel: bool) {
        if cancel {
            self.draft = self.before_pick.clone();
        }
        self.picker = 0;
        self.update_layout();
    }
    unsafe fn pick_click(&mut self, x: i32, y: i32) {
        let i = self.picker - 1;
        if (555..594).contains(&y) && x > 540 {
            self.picker_done(x < 656);
            return;
        }
        if (77..114).contains(&y) && x >= 626 {
            PostMessageW(self.h, WM_APP + 3, 0, 0);
            return;
        }
        if (128..168).contains(&y) && x > 490 {
            if x > 630 {
                self.refresh();
                return;
            }
            let n = if i == 0 {
                settings::menu(self.h, &["All apps", "Running"])
            } else {
                settings::menu(self.h, &["All apps", "Running", "Selected"])
            };
            if n > 0 {
                self.running[i] = n == 2;
                self.only = n == 3;
                self.offset[i] = 0
            }
            return;
        }
        if !(START..START + COUNT as i32 * ROW).contains(&y) {
            return;
        }
        let Some(&j) = self
            .rows(i)
            .get(self.offset[i] + ((y - START) / ROW) as usize)
        else {
            return;
        };
        let k = self.items[j].1.clone();
        if x >= 707 {
            self.details(&k);
            return;
        }
        if i == 0 {
            self.draft.trigger = k.clone();
            self.draft.extra.remove(&k);
            self.draft.targets.remove(&k);
            self.draft.force.remove(&k);
            self.picker_done(false);
        } else if name_only(&k) {
            self.info("Windows only supplied the process name. This app can be used as a trigger.")
        } else if !self.draft.targets.remove(&k) {
            self.draft.targets.insert(k);
        } else {
            self.draft.force.remove(&k);
        }
    }
    unsafe fn editable(&mut self) -> bool {
        if self.watch && (self.engine.active || !self.engine.pending.is_empty()) {
            self.info(
                "Pause watching to edit a running rule. This restores the apps PauseList closed.",
            );
            return false;
        }
        true
    }
    unsafe fn changed(&mut self) {
        let resume = self.watch;
        if resume {
            // Editing an idle watch can invalidate its saved rule indices.
            KillTimer(self.h, 1);
            self.watch = false;
            self.engine = Watch::default();
        }
        self.editing = false;
        self.home_offset = 0;
        self.profile();
        self.save();
        self.update_layout();
        if resume && self.cfg.profiles.iter().any(Profile::ready) {
            self.toggle_watch();
        }
    }
    pub unsafe fn click(&mut self, x: i32, y: i32) {
        if self.picker > 0 {
            self.pick_click(x, y);
            return;
        }
        if y < 55 && x > 675 {
            self.page(1);
            return;
        }
        if !self.editing {
            let h = self.height();
            if y >= h - 57 {
                if x >= 619 {
                    self.toggle_watch()
                } else if x >= 515 {
                    self.review()
                }
                return;
            }
            if (h - 125..h - 82).contains(&y) && self.editable() {
                self.new_rule = true;
                self.editing = true;
                self.draft = Profile {
                    enabled: true,
                    ..Default::default()
                };
                self.update_layout();
                return;
            }
            if (111..h - 135).contains(&y) {
                let idx = self.home_offset + ((y - 111) / 54) as usize;
                if idx >= self.cfg.profiles.len() || self.cfg.profiles[idx].trigger.is_empty() {
                    return;
                }
                if x >= 702 {
                    if self.editable() {
                        self.cfg.profiles[idx].enabled ^= true;
                        self.changed();
                    }
                    return;
                }
                self.cfg.index = idx;
                self.new_rule = false;
                self.editing = true;
                self.draft = self.cfg.profile().clone();
                self.update_layout();
            }
            return;
        }
        if (74..111).contains(&y) && x > 710 {
            self.draft.enabled ^= true;
            return;
        }
        if (74..111).contains(&y) && x < 146 || y >= 296 && (550..655).contains(&x) {
            self.editing = false;
            self.update_layout();
            return;
        }
        if (166..214).contains(&y) && x < 518 {
            self.picker = if x < 271 { 1 } else { 2 };
            self.before_pick = self.draft.clone();
            self.offset = [0, 0];
            self.running = [false, false];
            self.only = false;
            let edit = self.edit[self.picker - 1];
            SetWindowTextW(edit, wide("").as_ptr());
            self.refresh();
            self.update_layout();
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(edit);
            return;
        }
        if !(298..343).contains(&y) {
            return;
        }
        if x < 135 {
            self.refresh();
            let v: Vec<_> = preview(&self.live, &self.draft)
                .iter()
                .map(|k| self.name(k))
                .collect();
            self.info(&format!(
                "Apps that would receive a close request now\n\n{}",
                if v.is_empty() {
                    "None".into()
                } else {
                    v.join("\n")
                }
            ));
            return;
        }
        if !self.editable() {
            return;
        }
        if (140..258).contains(&x) && !self.new_rule && self.confirm("Delete this rule?") {
            self.cfg.profiles.remove(self.cfg.index);
            if self.cfg.profiles.is_empty() {
                self.cfg.profiles.push(Profile::default());
            }
            self.cfg.index = 0;
            self.changed();
            return;
        }
        if x < 655 {
            return;
        }
        if self.draft.trigger.is_empty() || self.draft.allowed().is_empty() {
            self.info("Choose a trigger and at least one app to close.");
            return;
        }
        if self.cfg.profiles.iter().enumerate().any(|(i, p)| {
            (self.new_rule || i != self.cfg.index)
                && p.trigger.eq_ignore_ascii_case(&self.draft.trigger)
        }) {
            self.info("This app already has a rule. Open that rule to edit it.");
            return;
        }
        self.draft.name = self.caption(&self.draft);
        if self.new_rule && !self.cfg.profiles[0].trigger.is_empty() {
            self.cfg.index = self.cfg.profiles.len();
            self.cfg.profiles.push(self.draft.clone());
        } else {
            *self.cfg.profile_mut() = self.draft.clone();
        }
        self.changed();
    }
}
