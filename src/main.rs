mod canvas;
mod config_gen;
mod hyprctl;
mod monitor;
mod profiles;

use canvas::{Cache, CanvasMessage};
use monitor::{Monitor, OrderedFloat, Resolution, Transform};
use profiles::Profile;

use iced::widget::{Space, button, checkbox, column, container, pick_list, row, text, text_input};
use iced::{Color, Element, Font, Length, Task, Theme};

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("hyprmon")
        .theme(app_theme)
        .run()
}

fn app_theme(_: &App) -> Theme {
    Theme::Dark
}

enum Status {
    Idle,
    Applying,
    Success(String),
    Error(String),
}

#[derive(Debug, Clone)]
enum Message {
    // Lifecycle
    MonitorsLoaded(Result<Vec<Monitor>, String>),
    RefreshMonitors,

    // Canvas
    Canvas(CanvasMessage),

    // Properties
    ResolutionSelected(Resolution),
    RefreshRateSelected(OrderedFloat),
    ScaleSelected(OrderedFloat),
    TransformSelected(Transform),
    PositionXChanged(String),
    PositionYChanged(String),
    ToggleEnabled(bool),
    SetPrimary,

    // Apply
    ApplyAll,
    ApplyResult(Result<(), String>),

    // Profiles
    ProfileSelected(String),
    ProfileLoaded(Result<Profile, String>),
    ProfileInputChanged(String),
    SaveProfile,
    ProfileSaved(Result<(), String>),
    DeleteProfile,
    ProfileDeleted(Result<(), String>),
    ProfilesListed(Vec<String>),
    ToggleSaveDialog,
}

struct App {
    monitors: Vec<Monitor>,
    selected: Option<usize>,
    canvas_cache: Cache,
    status: Status,
    config_preview: String,

    // Profiles
    profiles: Vec<String>,
    selected_profile: Option<String>,
    profile_input: String,
    show_save_dialog: bool,

    // Position text inputs (kept in sync with selected monitor)
    position_x_input: String,
    position_y_input: String,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let app = Self {
            monitors: Vec::new(),
            selected: None,
            canvas_cache: Cache::new(),
            status: Status::Idle,
            config_preview: String::new(),
            profiles: Vec::new(),
            selected_profile: None,
            profile_input: String::new(),
            show_save_dialog: false,
            position_x_input: String::new(),
            position_y_input: String::new(),
        };

        let task = Task::batch(vec![
            Task::perform(hyprctl::fetch_monitors(), Message::MonitorsLoaded),
            Task::perform(profiles::list_profiles(), Message::ProfilesListed),
        ]);

        (app, task)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::MonitorsLoaded(Ok(monitors)) => {
                self.monitors = monitors;
                self.selected = None;
                self.refresh_derived();
                self.status = Status::Idle;
            }
            Message::MonitorsLoaded(Err(e)) => {
                self.status = Status::Error(e);
            }
            Message::RefreshMonitors => {
                return Task::perform(hyprctl::fetch_monitors(), Message::MonitorsLoaded);
            }

            Message::Canvas(msg) => match msg {
                CanvasMessage::Select(i) => {
                    self.selected = Some(i);
                    self.sync_position_inputs();
                    self.canvas_cache.clear();
                }
                CanvasMessage::Deselect => {
                    self.selected = None;
                    self.canvas_cache.clear();
                }
                CanvasMessage::MoveMonitor { index, x, y } => {
                    if let Some(mon) = self.monitors.get_mut(index) {
                        mon.x = x;
                        mon.y = y;
                    }
                    self.sync_position_inputs();
                    self.refresh_derived();
                }
            },

            Message::ResolutionSelected(res) => {
                if let Some(mon) = self.selected_monitor_mut() {
                    mon.width = res.width;
                    mon.height = res.height;
                    if let Some(rate) = mon.rates_for_resolution(res.width, res.height).first() {
                        mon.refresh_rate = rate.0;
                    }
                }
                self.refresh_derived();
            }
            Message::RefreshRateSelected(rate) => {
                if let Some(mon) = self.selected_monitor_mut() {
                    mon.refresh_rate = rate.0;
                }
                self.refresh_derived();
            }
            Message::ScaleSelected(scale) => {
                if let Some(mon) = self.selected_monitor_mut() {
                    mon.scale = scale.0;
                }
                self.refresh_derived();
            }
            Message::TransformSelected(t) => {
                if let Some(mon) = self.selected_monitor_mut() {
                    mon.transform = t.to_u8();
                }
                self.refresh_derived();
            }
            Message::PositionXChanged(val) => {
                self.position_x_input = val.clone();
                if let Ok(x) = val.parse::<i32>() {
                    if let Some(mon) = self.selected_monitor_mut() {
                        mon.x = x;
                    }
                    self.refresh_derived();
                }
            }
            Message::PositionYChanged(val) => {
                self.position_y_input = val.clone();
                if let Ok(y) = val.parse::<i32>() {
                    if let Some(mon) = self.selected_monitor_mut() {
                        mon.y = y;
                    }
                    self.refresh_derived();
                }
            }
            Message::ToggleEnabled(enabled) => {
                if let Some(mon) = self.selected_monitor_mut() {
                    mon.enabled = enabled;
                }
                self.refresh_derived();
            }
            Message::SetPrimary => {
                let sel = self.selected;
                for (i, mon) in self.monitors.iter_mut().enumerate() {
                    mon.primary = Some(i) == sel;
                }
            }

            Message::ApplyAll => {
                self.status = Status::Applying;
                let monitors = self.monitors.clone();
                return Task::perform(hyprctl::apply_all(monitors), Message::ApplyResult);
            }
            Message::ApplyResult(Ok(())) => {
                self.status = Status::Success("Applied successfully".to_string());
                return Task::perform(hyprctl::fetch_monitors(), Message::MonitorsLoaded);
            }
            Message::ApplyResult(Err(e)) => {
                self.status = Status::Error(e);
            }

            Message::ProfilesListed(names) => {
                self.profiles = names;
            }
            Message::ProfileSelected(name) => {
                if name == "Save current\u{2026}" {
                    self.show_save_dialog = true;
                } else {
                    self.selected_profile = Some(name.clone());
                    return Task::perform(profiles::load_profile(name), Message::ProfileLoaded);
                }
            }
            Message::ProfileLoaded(Ok(profile)) => {
                self.monitors = profile.monitors;
                self.selected = None;
                self.refresh_derived();
                self.status = Status::Success("Profile loaded".to_string());
            }
            Message::ProfileLoaded(Err(e)) => {
                self.status = Status::Error(e);
            }
            Message::ProfileInputChanged(val) => {
                self.profile_input = val;
            }
            Message::SaveProfile => {
                let name = self.profile_input.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                self.show_save_dialog = false;
                let profile = Profile {
                    name,
                    monitors: self.monitors.clone(),
                };
                self.profile_input.clear();
                return Task::perform(profiles::save_profile(profile), Message::ProfileSaved);
            }
            Message::ProfileSaved(Ok(())) => {
                self.status = Status::Success("Profile saved".to_string());
                return Task::perform(profiles::list_profiles(), Message::ProfilesListed);
            }
            Message::ProfileSaved(Err(e)) => {
                self.status = Status::Error(e);
            }
            Message::DeleteProfile => {
                if let Some(name) = self.selected_profile.take() {
                    return Task::perform(profiles::delete_profile(name), Message::ProfileDeleted);
                }
            }
            Message::ProfileDeleted(Ok(())) => {
                self.status = Status::Success("Profile deleted".to_string());
                return Task::perform(profiles::list_profiles(), Message::ProfilesListed);
            }
            Message::ProfileDeleted(Err(e)) => {
                self.status = Status::Error(e);
            }
            Message::ToggleSaveDialog => {
                self.show_save_dialog = !self.show_save_dialog;
            }
        }

        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        // --- Toolbar ---
        let mut profile_options: Vec<String> = self.profiles.clone();
        profile_options.push("Save current\u{2026}".to_string());

        let profile_dropdown = pick_list(
            profile_options,
            self.selected_profile.clone(),
            Message::ProfileSelected,
        )
        .placeholder("Profiles");

        let delete_btn = if self.selected_profile.is_some() {
            button("Delete Profile").on_press(Message::DeleteProfile)
        } else {
            button("Delete Profile")
        };

        let apply_btn = if matches!(self.status, Status::Applying) {
            button("Applying\u{2026}")
        } else {
            button("Apply").on_press(Message::ApplyAll)
        };

        let toolbar = row![
            profile_dropdown,
            delete_btn,
            Space::new().width(Length::Fill),
            button("Refresh").on_press(Message::RefreshMonitors),
            apply_btn,
        ]
        .spacing(8)
        .padding(4);

        // --- Save dialog ---
        let save_dialog = if self.show_save_dialog {
            Some(
                row![
                    text_input("Profile name", &self.profile_input)
                        .on_input(Message::ProfileInputChanged)
                        .on_submit(Message::SaveProfile),
                    button("Save").on_press(Message::SaveProfile),
                    button("Cancel").on_press(Message::ToggleSaveDialog),
                ]
                .spacing(6)
                .padding(4),
            )
        } else {
            None
        };

        // --- Canvas ---
        let canvas_widget: Element<CanvasMessage> =
            iced::widget::canvas::Canvas::new(canvas::MonitorCanvas {
                monitors: &self.monitors,
                selected: self.selected,
                cache: &self.canvas_cache,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let canvas_el = canvas_widget.map(Message::Canvas);

        // --- Properties panel ---
        let properties = self.selected.and_then(|idx| {
            let mon = self.monitors.get(idx)?;

            let resolutions = mon.unique_resolutions();
            let current_res = Resolution {
                width: mon.width,
                height: mon.height,
            };

            let rates = mon.rates_for_resolution(mon.width, mon.height);
            let current_rate = OrderedFloat(mon.refresh_rate);

            let scales = vec![
                OrderedFloat(0.5),
                OrderedFloat(0.75),
                OrderedFloat(1.0),
                OrderedFloat(1.25),
                OrderedFloat(1.5),
                OrderedFloat(2.0),
                OrderedFloat(3.0),
            ];

            let props = column![
                text(format!("Selected: {}", mon.name)).size(14),
                row![
                    text("Resolution").size(12),
                    pick_list(resolutions, Some(current_res), Message::ResolutionSelected),
                    text("Rate").size(12),
                    pick_list(rates, Some(current_rate), Message::RefreshRateSelected),
                    text("Scale").size(12),
                    pick_list(
                        scales,
                        Some(OrderedFloat(mon.scale)),
                        Message::ScaleSelected
                    ),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
                row![
                    text("Transform").size(12),
                    pick_list(
                        Transform::ALL.to_vec(),
                        Some(Transform::from_u8(mon.transform)),
                        Message::TransformSelected,
                    ),
                    text("X").size(12),
                    text_input("X", &self.position_x_input)
                        .on_input(Message::PositionXChanged)
                        .width(70),
                    text("Y").size(12),
                    text_input("Y", &self.position_y_input)
                        .on_input(Message::PositionYChanged)
                        .width(70),
                    checkbox(mon.enabled)
                        .label("Enabled")
                        .on_toggle(Message::ToggleEnabled),
                    button(if mon.primary {
                        "Primary"
                    } else {
                        "Set Primary"
                    })
                    .on_press(Message::SetPrimary),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            ]
            .spacing(4)
            .padding(4);

            Some(props)
        });

        // --- Config preview ---
        let config_section = if !self.config_preview.is_empty() {
            Some(container(text(&self.config_preview).font(Font::MONOSPACE).size(12)).padding(4))
        } else {
            None
        };

        // --- Status bar ---
        let status_bar: Element<Message> = match &self.status {
            Status::Idle => text("").into(),
            Status::Applying => text("Applying\u{2026}")
                .color(Color::from_rgb(0.8, 0.8, 0.2))
                .into(),
            Status::Success(msg) => text(msg).color(Color::from_rgb(0.2, 0.8, 0.2)).into(),
            Status::Error(msg) => text(msg).color(Color::from_rgb(0.9, 0.2, 0.2)).into(),
        };

        // --- Compose layout ---
        let mut main_col = column![toolbar].spacing(4);

        if let Some(dialog) = save_dialog {
            main_col = main_col.push(dialog);
        }

        main_col = main_col.push(canvas_el);

        if let Some(props) = properties {
            main_col = main_col.push(props);
        }
        if let Some(config) = config_section {
            main_col = main_col.push(config);
        }

        main_col = main_col.push(container(status_bar).padding(2));

        container(main_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(8)
            .into()
    }

    fn selected_monitor_mut(&mut self) -> Option<&mut Monitor> {
        self.selected.and_then(|idx| self.monitors.get_mut(idx))
    }

    fn sync_position_inputs(&mut self) {
        if let Some(mon) = self.selected.and_then(|i| self.monitors.get(i)) {
            self.position_x_input = mon.x.to_string();
            self.position_y_input = mon.y.to_string();
        }
    }

    fn refresh_derived(&mut self) {
        self.config_preview = config_gen::generate_config(&self.monitors);
        self.canvas_cache.clear();
    }
}
