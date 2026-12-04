//! The Policies window: privacy, terms, disclosures and credits, readable offline. Opened from
//! the small "Policies" link at the bottom of the sidebar.

use egui::{RichText, Ui, Vec2};
use sedge_kit as kit;

pub const UPDATED: &str = "December 4, 2026";
const SITE: &str = "https://webhookstudioapps.netlify.app";

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Privacy,
    Terms,
    Credits,
}

/// A block of policy text: a heading, then paragraphs. Lines starting with "• " are bullets.
struct Section {
    heading: &'static str,
    body: &'static [&'static str],
}

const PRIVACY: &[Section] = &[
    Section {
        heading: "The short version",
        body: &["Finch has no accounts, no ads, no analytics and no tracking. Everything it keeps stays on your computer, and nothing is sent to webhookstudios."],
    },
    Section {
        heading: "What Finch keeps on your computer",
        body: &[
            "• Your subscriptions, episode progress, Up Next, favorite and recent stations (library.json in Finch's data folder).",
            "• Your settings (settings.json in Finch's settings folder).",
            "• Downloaded episodes, in the folder chosen in Preferences.",
            "• A list of the songs in your music folders and their details (music.json in Finch's data folder), and album covers taken from those songs, in Finch's cache folder. Finch only reads your music files; it never changes or uploads them.",
            "• Shrunk copies of cover art and station logos, in Finch's cache folder.",
            "You can delete any of these at any time. Removing Finch does not delete them on its own.",
        ],
    },
    Section {
        heading: "Who Finch talks to, and why",
        body: &[
            "Finch connects to other services to find and play shows and stations. Each one receives the usual technical details of a web request, such as your IP address, and the name and version of Finch. We don't receive or control that data; each service's own policy applies.",
            "• Apple's public podcast directory (itunes.apple.com and rss.applemarketingtools.com): for the Top Shows chart and searches. It receives your search words and your chosen country. No Apple account is used.",
            "• Radio Browser (radio-browser.info), a volunteer-run station directory: for finding stations. When you play a station, Finch tells Radio Browser that it was played, as Radio Browser asks players to do, so its popularity lists stay useful. That report contains only the station's id.",
            "• Podcast publishers and their hosting services: when you subscribe, check for new episodes, play, or download. Many podcast links pass through measurement services the publisher chose, which may count downloads.",
            "• Radio stations' own servers: when you play a station.",
            "• The servers that hold cover art and station logos: when they're first shown.",
            "• Your system's media controls (for example the top-bar player on Linux): Finch shares the title and artwork of what's playing with your own computer so its controls can show it. This stays on your computer.",
        ],
    },
    Section {
        heading: "Children",
        body: &["Finch is not directed at children under 13 and does not knowingly collect information from anyone. Podcasts and stations come from independent publishers and are not reviewed by us; some may contain material meant for adults."],
    },
    Section {
        heading: "Changes",
        body: &["If this changes, the date at the top changes too, and the update ships with a new version of Finch."],
    },
];

const TERMS: &[Section] = &[
    Section {
        heading: "Free software",
        body: &["Finch is free software released under the GNU General Public License, version 2 or later (GPL-2.0-or-later). You may use, study, share and change it under that license. Its source code is on GitHub."],
    },
    Section {
        heading: "No warranty",
        body: &["As the license says, Finch is provided “as is”, without warranty of any kind, express or implied, including fitness for a particular purpose. To the extent the law allows, webhookstudios is not liable for any loss or damage from using it."],
    },
    Section {
        heading: "Shows and stations belong to their creators",
        body: &[
            "Finch is a player. It does not host, own, review or endorse any podcast or station. All episodes, artwork, descriptions and streams belong to their publishers and are delivered straight from them. Their own terms apply, and questions about content go to them.",
            "Downloads are for your own listening. Please respect publishers' rights and don't redistribute what you download.",
        ],
    },
    Section {
        heading: "Outside services",
        body: &["Finch relies on services we don't run, including Apple's public podcast directory and Radio Browser. They can change or stop at any time, which may affect parts of Finch. Their own terms and policies apply."],
    },
    Section {
        heading: "Trademarks and affiliation",
        body: &["Apple is a trademark of Apple Inc. Other names belong to their owners. webhookstudios is an independent project and is not affiliated with or endorsed by Apple, Radio Browser, or any podcast publisher or station."],
    },
];

const CREDITS: &[Section] = &[
    Section {
        heading: "Finch",
        body: &["© webhookstudios. Licensed under GPL-2.0-or-later."],
    },
    Section {
        heading: "Fonts and icons",
        body: &[
            "• Young Serif, by Bastien Sozeau, under the SIL Open Font License 1.1.",
            "• Public Sans, by the U.S. Web Design System, under the SIL Open Font License 1.1.",
            "• Phosphor Icons, under the MIT License.",
        ],
    },
    Section {
        heading: "Open-source libraries",
        body: &[
            "Finch is built with these projects, among others. Thank you to everyone who works on them.",
            "• egui and eframe (MIT or Apache-2.0): the interface.",
            "• Symphonia (MPL-2.0): reading and decoding audio. Its source code is available at github.com/pdeljanov/Symphonia.",
            "• Lofty (MIT or Apache-2.0): reading song details and covers.",
            "• rfd (MIT): the system's file and folder pickers.",
            "• cpal (Apache-2.0): sound output.",
            "• souvlaki (MIT): system media controls.",
            "• ureq (MIT or Apache-2.0), rustls (Apache-2.0, ISC or MIT): web connections.",
            "• quick-xml (MIT), serde (MIT or Apache-2.0), chrono (MIT or Apache-2.0), image (MIT or Apache-2.0).",
            "The full license texts ship with Finch's source code.",
        ],
    },
    Section {
        heading: "Directories",
        body: &["Station listings come from the Radio Browser community. Podcast search and charts come from Apple's public podcast directory."],
    },
];

fn section(ui: &mut Ui, s: &Section) {
    let p = kit::palette(ui.ctx());
    ui.add_space(10.0);
    ui.label(kit::display(s.heading, 16.5));
    ui.add_space(2.0);
    for para in s.body {
        if let Some(b) = para.strip_prefix("• ") {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").color(p.muted));
                ui.add(egui::Label::new(b).wrap());
            });
        } else {
            ui.add(egui::Label::new(*para).wrap());
            ui.add_space(2.0);
        }
    }
}

/// The window body. Returns a web address to open, if a link was clicked.
pub fn show(ui: &mut Ui, tab: &mut Tab) -> Option<String> {
    let p = kit::palette(ui.ctx());
    let mut open = None;
    ui.set_width(520.0);
    ui.horizontal(|ui| {
        for (t, label) in [(Tab::Privacy, "Privacy"), (Tab::Terms, "Terms"), (Tab::Credits, "Credits")] {
            if ui.add(egui::Button::new(label).selected(*tab == t).min_size(Vec2::new(90.0, 30.0))).clicked() {
                *tab = t;
            }
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new(format!("Last updated {UPDATED}")).size(12.5).color(p.muted));
    egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
        let list = match tab {
            Tab::Privacy => PRIVACY,
            Tab::Terms => TERMS,
            Tab::Credits => CREDITS,
        };
        for s in list {
            section(ui, s);
        }
        ui.add_space(8.0);
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new("The website's policies:").size(13.0).color(p.muted));
        if ui.link(RichText::new("Privacy").size(13.0)).clicked() {
            open = Some(format!("{SITE}/privacy.html"));
        }
        if ui.link(RichText::new("Terms").size(13.0)).clicked() {
            open = Some(format!("{SITE}/terms.html"));
        }
        if ui.link(RichText::new("Accessibility").size(13.0)).clicked() {
            open = Some(format!("{SITE}/accessibility.html"));
        }
    });
    open
}
