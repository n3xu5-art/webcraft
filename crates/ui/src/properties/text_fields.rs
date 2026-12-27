//! How an element's words are set (WC-47, `docs/design.md` §46): the font, how heavy, how far apart the lines and the letters are, capitals,
//! and where the lines stand. What is inside the element follows each, unless it has its own.

use std::ops::RangeInclusive;

use egui::Ui;
use webcraft_model::{Case, LETTER_SPACINGS, LINE_HEIGHTS, Site, Style, TextAlign};
use webcraft_preview::Words;

use super::{Edit, Facts, PropertiesState, group, number};
use crate::pick::{Pick, entries};
use crate::tips::Tip;
use crate::{tc, tf, tr};

/// The smallest line height the field steps down to; the site file may hold a smaller one.
const LEAST_LINE: f64 = 0.1;

pub(super) fn text_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, site: &Site, edits: &mut Vec<Edit>) {
    group(ui, tr("Text style"), |ui| {
        let style = &facts.element.style;
        if !site.fonts.is_empty() || style.font.is_some() {
            let fonts: Vec<(String, String)> = site.fonts.iter().map(|f| (f.id.clone(), f.name.clone())).collect();
            choice(ui, "font", tr("Font"), tr("One of the site's fonts."), style.font.as_ref(), fonts, |s, font| s.font = font, edits);
        }
        let weights = [
            (100, tr("Thin")),
            (200, tr("Extra light")),
            (300, tc("font weight", "Light")),
            (400, tr("Regular")),
            (500, tr("Medium")),
            (600, tr("Semibold")),
            (700, tr("Bold")),
            (800, tr("Extra bold")),
            (900, tr("Black")),
        ];
        let mut weights: Vec<(u16, String)> = weights.map(|(weight, name)| (weight, name.to_owned())).to_vec();
        if let Some(own) = style.weight.filter(|own| weights.iter().all(|(w, _)| w != own)) {
            weights.push((own, tf("Its own: {n}", &[("n", &own.to_string())])));
        }
        choice(
            ui,
            "weight",
            tr("Weight"),
            tr("How heavy the letters are. A font without the weight you choose shows the nearest it has."),
            style.weight.as_ref(),
            weights,
            |s, weight| s.weight = weight,
            edits,
        );
        let line = Words::of_page(&site.theme).line;
        let lines = LEAST_LINE..=LINE_HEIGHTS.1;
        spaced(
            ui,
            state,
            "line-height",
            [tr("Line height"), tr("Lines as around it")],
            style.line_height,
            line,
            lines,
            |s, v| s.line_height = v,
            edits,
        );
        let letters = LETTER_SPACINGS.0..=LETTER_SPACINGS.1;
        spaced(
            ui,
            state,
            "letter-spacing",
            [tr("Letter spacing"), tr("Letters as around it")],
            style.letter_spacing,
            0.0,
            letters,
            |s, v| s.letter_spacing = v,
            edits,
        );
        let cases = vec![
            (Case::AsWritten, tr("As you type them").to_owned()),
            (Case::Upper, tr("All capitals").to_owned()),
            (Case::Lower, tr("No capitals").to_owned()),
            (Case::Capitalize, tr("A capital on each word").to_owned()),
        ];
        let tip = tr("How capitals are shown. The words stay as you typed them.");
        choice(ui, "case", tr("Capitals"), tip, style.case.as_ref(), cases, |s, case| s.case = case, edits);
        let sides = vec![
            (TextAlign::Start, tr("At the start").to_owned()),
            (TextAlign::Center, tr("In the middle").to_owned()),
            (TextAlign::End, tr("At the end").to_owned()),
        ];
        let tip = tr("Where each line stands in its space. The start is where reading starts.");
        choice(ui, "side", tr("Lines stand"), tip, style.align.as_ref(), sides, |s, side| s.align = side, edits);
    });
}

/// A drop-down that sets one thing about the words to one of `choices`, or leaves it to what is around the element.
#[allow(clippy::too_many_arguments)]
fn choice<T: Clone + PartialEq + 'static>(
    ui: &mut Ui,
    key: &'static str,
    label: &'static str,
    tip: &'static str,
    current: Option<&T>,
    choices: Vec<(T, String)>,
    set: impl Fn(&mut Style, Option<T>) + 'static,
    edits: &mut Vec<Edit>,
) {
    let mut names = vec![tr("Same as around it").to_owned()];
    names.extend(choices.iter().map(|(_, name)| name.clone()));
    let at = current.and_then(|now| choices.iter().position(|(value, _)| value == now)).map_or(0, |at| at + 1);
    let (response, picked) = Pick::new(("webcraft-text", key), label, &entries(&names), at).show(ui);
    let _ = response.tip(tip);
    if let Some(picked) = picked {
        let value = picked.checked_sub(1).and_then(|at| choices.get(at)).map(|(value, _)| value.clone());
        edits.push(Edit::Style(Box::new(move |s| set(s, value))));
    }
}

/// A number beside a tick that leaves it to what is around the element. `labels` are the number's and the tick's.
#[allow(clippy::too_many_arguments)]
fn spaced(
    ui: &mut Ui,
    state: &mut PropertiesState,
    key: &'static str,
    labels: [&'static str; 2],
    current: Option<f64>,
    usual: f64,
    range: RangeInclusive<f64>,
    set: impl Fn(&mut Style, Option<f64>) + Copy + 'static,
    edits: &mut Vec<Edit>,
) {
    let [name, tick] = labels;
    let shown = current.unwrap_or(usual);
    if let Some(value) = ui.horizontal(|ui| number(state, ui, key, name, shown, range, current.is_some())).inner {
        edits.push(Edit::Style(Box::new(move |s| set(s, Some(value)))));
    }
    let mut ticked = current.is_none();
    if ui.checkbox(&mut ticked, tick).tip(tr("Leaves this to what is around this part.")).changed() {
        edits.push(Edit::Style(Box::new(move |s| set(s, (!ticked).then_some(usual)))));
    }
}
