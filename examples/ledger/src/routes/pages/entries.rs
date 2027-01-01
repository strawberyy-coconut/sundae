//! `/entries` — entry list and validated add form.

use sundae::widget::{button, column, container, row, text, text_input};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub description: String,
    pub amount: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    DescriptionChanged(String),
    AmountChanged(String),
    Submit,
    Open(u64),
    ToggleReimbursed(u64),
    Remove(u64),
}

/// Parse a positive whole-currency amount into cents.
pub fn parse_amount(input: &str) -> Result<u32, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("An entry needs an amount.".to_owned());
    }
    let units = trimmed
        .parse::<u32>()
        .map_err(|_| format!("`{trimmed}` is not a positive whole number of currency units."))?;
    if units == 0 {
        return Err("Amount must be greater than zero.".to_owned());
    }
    units
        .checked_mul(100)
        .ok_or_else(|| "Amount is too large.".to_owned())
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page::default(), Cmd::none())
    }

    pub fn update(state: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::DescriptionChanged(value) => {
                state.description = value;
                state.error = None;
                Cmd::none()
            }
            Message::AmountChanged(value) => {
                state.amount = value;
                state.error = None;
                Cmd::none()
            }
            Message::Submit => {
                let description = state.description.trim().to_owned();
                if description.is_empty() {
                    state.error = Some("An entry needs a description.".to_owned());
                    return Cmd::none();
                }
                match parse_amount(&state.amount) {
                    Ok(amount_cents) => {
                        state.description.clear();
                        state.amount.clear();
                        state.error = None;
                        Cmd::send(crate::routes::state::Message::Add {
                            description,
                            amount_cents,
                        })
                    }
                    Err(error) => {
                        state.error = Some(error);
                        Cmd::none()
                    }
                }
            }
            Message::Open(id) => Cmd::push(Route::EntryPage { id }),
            Message::ToggleReimbursed(id) => {
                Cmd::send(crate::routes::state::Message::ToggleReimbursed(id))
            }
            Message::Remove(id) => Cmd::send(crate::routes::state::Message::Remove(id)),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, ledger: state::View<'_>) -> View<Message> {
        let description: View<Message> = text_input("What was it for?", &page.description)
            .on_input(Message::DescriptionChanged)
            .on_submit(Message::Submit)
            .into();
        let amount: View<Message> = text_input("Amount (whole units)", &page.amount)
            .on_input(Message::AmountChanged)
            .on_submit(Message::Submit)
            .into();
        let add: View<Message> = button(text("Add entry")).on_press(Message::Submit).into();

        let mut children: Vec<View<Message>> = vec![
            text("Entries are owned by the root state scope; form drafts and validation errors stay in this page.").into(),
            row([description, amount, add]).spacing(8).into(),
        ];
        if let Some(error) = &page.error {
            children.push(text(format!("Validation error: {error}")).into());
        }

        for entry in ledger.entries() {
            let status = if entry.reimbursed {
                "reimbursed"
            } else {
                "outstanding"
            };
            let line: View<Message> = text(format!(
                "#{} {} — {} ({})",
                entry.id,
                entry.description,
                state::format_cents(entry.amount_cents),
                status
            ))
            .into();
            let open: View<Message> = button(text("Open"))
                .on_press(Message::Open(entry.id))
                .into();
            let toggle: View<Message> =
                button(text(if entry.reimbursed { "Unmark" } else { "Mark" }))
                    .on_press(Message::ToggleReimbursed(entry.id))
                    .into();
            let remove: View<Message> = button(text("Remove"))
                .on_press(Message::Remove(entry.id))
                .into();
            children.push(row([line, open, toggle, remove]).spacing(8).into());
        }

        if let Some(notice) = ledger.notice() {
            children.push(text(notice.to_owned()).into());
        }

        container(column(children).spacing(8)).padding(16).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_validated_and_converted_to_cents() {
        assert_eq!(parse_amount(" 12 ").unwrap(), 1200);
        assert!(parse_amount("").is_err());
        assert!(parse_amount("0").is_err());
        assert!(parse_amount("-4").is_err());
        assert!(parse_amount("1.5").is_err());
    }
}
