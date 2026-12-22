use super::*;

// Keep pointer capture and keyboard focus stable across locale changes.
fn toggle(ui: &Ui, r: Rect, key: &'static str, label: &str, value: &mut bool, enabled: bool) {
    let resp = ui.interact(
        r,
        Id::new(("alert", key)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if resp.clicked() && enabled {
        *value = !*value;
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *value, label));
    let p = r.right_center() - vec2(19., 0.);
    let track = Rect::from_center_size(p, vec2(36., 20.));
    let mut color = if *value { ACCENT } else { LINE };
    if enabled {
        if resp.has_focus() || resp.hovered() {
            color = tint(TEXT, color, 0.12);
            ui.painter().rect_stroke(
                track.expand(2.),
                12.,
                Stroke::new(1_f32, DIM),
                StrokeKind::Outside,
            );
        }
        resp.on_hover_cursor(CursorIcon::PointingHand);
    } else {
        color = tint(color, PANEL, 0.4);
    }
    fill(ui, track, 10., color);
    ui.painter().circle_filled(
        p + vec2(if *value { 8. } else { -8. }, 0.),
        7.,
        if *value {
            SIDE
        } else if enabled {
            TEXT
        } else {
            DIM
        },
    );
}

impl App {
    pub(crate) fn notification_settings(&mut self, ui: &mut Ui, r: Rect) {
        let x = r.left();
        let y = r.top();
        let right = r.right();
        let w = r.width();
        if tool(
            ui,
            rect(x, y + 1., 34., 34.),
            "back-settings",
            ic::ARROW_LEFT,
            tr!("Settings", "Réglages"),
            MUTED,
        ) {
            self.page = Page::Settings;
        }
        bold(ui, pos2(x + 46., y + 18.), "Notifications", 28., TEXT);
        let tray = self.inbox.tray_available;
        if tray
            && button(
                ui,
                rect(right - 176., y, 176., 36.),
                "test-alert",
                tr!("Send a test", "Envoyer un test"),
                ic::BELL_RINGING,
                false,
            )
        {
            self.inbox.test_alert = true;
        }
        let banner = rect(x, y + 56., w, 88.);
        panel(ui, banner, 13., tint(ACCENT, PANEL, 0.035));
        let cy = banner.center().y;
        ui.painter().image(
            self.logo.id(),
            rect(x + 19., cy - 20., 40., 40.),
            rect(0., 0., 1., 1.),
            C::WHITE,
        );
        let mut a = self.prefs.alerts.clone();
        let title = tr!("Keep running when closed", "Rester actif à la fermeture");
        clip(
            ui,
            pos2(x + 76., cy - 11.),
            w - 335.,
            title,
            17.,
            TEXT,
            true,
        );
        let hint = if !tray {
            tr!(
                "Tray unavailable. Closing the window will quit GitLuneo.",
                "Icône indisponible. Fermer la fenêtre quittera GitLuneo."
            )
        } else {
            tr!(
                "Right-click the moon near the clock to quit.",
                "Pour quitter, fais un clic droit sur la lune près de l’heure."
            )
        };
        clip(
            ui,
            pos2(x + 76., cy + 14.),
            w - 310.,
            hint,
            13.,
            if tray { MUTED } else { GOLD },
            false,
        );
        if tray
            && button(
                ui,
                rect(right - 220., cy - 17., 144., 34.),
                "hide-now",
                tr!("Hide now", "Masquer"),
                ic::ARROWS_IN_SIMPLE,
                false,
            )
        {
            self.inbox.hide = true;
        }
        toggle(
            ui,
            rect(right - 60., cy - 20., 40., 40.),
            "keep_running",
            title,
            &mut a.keep_running,
            tray,
        );
        let top = banner.bottom() + 16.;
        let col = (w - 16.) * 0.5;
        let h = (r.bottom() - top).min(398.);
        let left = rect(x, top, col, h);
        let events = left.translate(vec2(col + 16., 0.));
        for (area, title) in [
            (left, tr!("Delivery", "Affichage")),
            (events, tr!("Events", "Événements")),
        ] {
            panel(ui, area, 13., PANEL);
            bold(ui, area.min + vec2(19., 26.), title, 17., TEXT);
            separator(
                ui,
                area.min + vec2(18., 50.),
                area.right_top() + vec2(-18., 50.),
            );
        }
        let height = (h - 60.) / 3.;
        let option = |i: usize,
                      key: &'static str,
                      label: &str,
                      subtitle: &str,
                      checked: &mut bool,
                      enabled: bool| {
            let row = rect(x + 18., top + 55. + height * i as f32, col - 36., height);
            toggle(ui, row, key, label, checked, enabled);
            clip(
                ui,
                row.left_center() - vec2(0., 14.),
                row.width() - 46.,
                label,
                14.4,
                if enabled { TEXT } else { DIM },
                true,
            );
            let mut job = egui::text::LayoutJob::simple(
                subtitle.into(),
                font(12.8, false),
                if enabled { MUTED } else { DIM },
                row.width() - 48.,
            );
            job.wrap.max_rows = 2;
            let galley = ui.painter().layout_job(job);
            ui.painter()
                .galley(row.left_center() + vec2(0., 1.), galley, MUTED);
            if i < 2 {
                separator(ui, row.left_bottom(), row.right_bottom());
            }
        };
        option(
            0,
            "desktop",
            tr!("Windows notifications", "Notifications Windows"),
            tr!(
                "Show grouped alerts when GitLuneo is in the background.",
                "Regrouper les alertes quand GitLuneo est en arrière-plan."
            ),
            &mut a.desktop,
            tray,
        );
        option(
            1,
            "details",
            tr!("Show details", "Afficher les détails"),
            tr!(
                "Include repository and branch names in Windows alerts.",
                "Inclure les noms des dépôts et branches dans les alertes Windows."
            ),
            &mut a.details,
            tray && a.desktop,
        );
        option(
            2,
            "favorites_only",
            tr!("Favorites only", "Favoris uniquement"),
            tr!(
                "Filter the mini dashboard and alerts. App updates always get through.",
                "Filtrer le mini-tableau et les alertes, sauf les mises à jour de l’appli."
            ),
            &mut a.favorites_only,
            true,
        );
        let height = (h - 60.) / 6.;
        for (i, (key, symbol, color, label, checked, tip)) in [
            (
                "pushes",
                ic::CLOUD_ARROW_UP,
                BLUE,
                tr!("Remote commits", "Commits distants"),
                &mut a.pushes,
                tr!(
                    "A branch moved on GitHub.",
                    "Une branche a changé sur GitHub."
                ),
            ),
            (
                "branches",
                ic::GIT_BRANCH,
                MINT,
                tr!("Branches & repositories", "Branches et dépôts"),
                &mut a.branches,
                tr!(
                    "New repositories and branches created or deleted on GitHub.",
                    "Nouveaux dépôts et branches créées ou supprimées sur GitHub."
                ),
            ),
            (
                "local",
                ic::GIT_COMMIT,
                ACCENT,
                tr!("Local commits", "Commits locaux"),
                &mut a.local,
                tr!(
                    "Branch changes on this PC that have not been seen on the remote.",
                    "Changements sur ce PC encore absents de l’origine connue."
                ),
            ),
            (
                "pulls",
                ic::GIT_PULL_REQUEST,
                palette(1),
                tr!("New pull requests", "Nouvelles pull requests"),
                &mut a.pulls,
                tr!(
                    "New pull requests since the previous sync.",
                    "Pull requests créées depuis la dernière synchronisation."
                ),
            ),
            (
                "failures",
                ic::X_CIRCLE,
                RED,
                tr!("Failed GitHub Actions", "Échecs GitHub Actions"),
                &mut a.failures,
                tr!(
                    "Checks repositories in turn. Adds up to four requests a minute.",
                    "Vérifie les dépôts à tour de rôle. Jusqu’à quatre requêtes de plus par minute."
                ),
            ),
            (
                "releases",
                ic::DOWNLOAD_SIMPLE,
                GOLD,
                tr!("GitLuneo updates", "Mises à jour de GitLuneo"),
                &mut a.releases,
                tr!(
                    "Notify when the update checker finds a release.",
                    "Prévenir quand la recherche de mises à jour trouve une version."
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = rect(
                events.left() + 18.,
                top + 55. + height * i as f32,
                col - 36.,
                height,
            );
            icon(
                ui,
                row.left_center() + vec2(10., 0.),
                symbol,
                19.,
                if *checked { color } else { DIM },
            );
            clip(
                ui,
                row.left_center() + vec2(33., 0.),
                row.width() - 81.,
                label,
                14.,
                TEXT,
                false,
            );
            toggle(ui, row, key, label, checked, true);
            ui.interact(row, Id::new(("tip", i)), Sense::hover())
                .on_hover_text(tip);
        }
        if a != self.prefs.alerts {
            self.prefs.alerts = a;
            self.alerts_changed();
        }
    }
}
