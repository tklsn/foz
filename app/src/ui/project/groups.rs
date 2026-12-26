//! Como as etapas do motor viram linhas na tela, e as contagens delas. Só funções puras.

use crate::engine::{Step, StepStatus};

/// Uma linha da lista: os índices apontam para as etapas.
#[derive(Debug, PartialEq)]
pub enum Row<'a> {
    Single(usize),
    /// Cenários e histórias de um épico dividem a linha: o nome não se repete.
    Epic {
        name: &'a str,
        scenarios: Option<usize>,
        stories: Option<usize>,
    },
}

pub fn rows(steps: &[Step]) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    // O número do épico de cada linha de épico já criada, e onde ela está.
    let mut epics: Vec<(&str, usize)> = Vec::new();
    for (ix, step) in steps.iter().enumerate() {
        let Some((kind @ ("cenarios" | "historias"), number)) = step.id.split_once(':') else {
            rows.push(Row::Single(ix));
            continue;
        };
        let known = epics.iter().find(|(known, _)| *known == number).map(|(_, at)| *at);
        let at = known.unwrap_or_else(|| {
            // O último “: ”, porque o nome do épico pode ter dois-pontos.
            let name = step.name.rsplit_once(": ").map_or(step.name.as_str(), |(epic, _)| epic);
            rows.push(Row::Epic { name, scenarios: None, stories: None });
            epics.push((number, rows.len() - 1));
            rows.len() - 1
        });
        if let Row::Epic { scenarios, stories, .. } = &mut rows[at] {
            *(if kind == "cenarios" { scenarios } else { stories }) = Some(ix);
        }
    }
    rows
}

#[derive(Debug, PartialEq)]
pub struct Tally {
    pub done: usize,
    pub total: usize,
    pub failed: usize,
    /// Os épicos ainda não foram definidos: o total vai crescer.
    pub epics_pending: bool,
}

pub fn tally(steps: &[Step]) -> Tally {
    let count = |status| steps.iter().filter(|step| step.status == status).count();
    let has_epics = steps.iter().any(|step| step.id.contains(':'));
    Tally {
        done: count(StepStatus::Done),
        total: steps.len(),
        failed: count(StepStatus::Failed),
        epics_pending: !has_epics && steps.iter().any(|step| step.id == "epicos" && step.status != StepStatus::Done),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str, name: &str, status: StepStatus) -> Step {
        Step { id: id.into(), name: name.into(), status, file: None }
    }

    #[test]
    fn puts_each_epic_in_one_row() {
        let steps = [
            step("epicos", "Épicos", StepStatus::Done),
            step("cenarios:1", "Busca: filtros: cenários BDD", StepStatus::Done),
            step("historias:1", "Busca: filtros: histórias", StepStatus::Pending),
            step("cenarios:2", "Conta: cenários BDD", StepStatus::Failed),
            step("historias:2", "Conta: histórias", StepStatus::Pending),
            step("roadmap", "Roadmap", StepStatus::Pending),
        ];
        assert_eq!(
            rows(&steps),
            [
                Row::Single(0),
                Row::Epic { name: "Busca: filtros", scenarios: Some(1), stories: Some(2) },
                Row::Epic { name: "Conta", scenarios: Some(3), stories: Some(4) },
                Row::Single(5),
            ]
        );
        assert_eq!(tally(&steps), Tally { done: 2, total: 6, failed: 1, epics_pending: false });
    }

    #[test]
    fn warns_that_the_total_will_grow() {
        let mut steps = vec![step("contexto", "Contexto", StepStatus::Done)];
        steps.push(step("epicos", "Épicos", StepStatus::Running));
        assert!(tally(&steps).epics_pending);
        steps[1].status = StepStatus::Done;
        assert!(!tally(&steps).epics_pending);
    }
}
