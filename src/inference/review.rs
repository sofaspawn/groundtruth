use super::*;
use crate::{active::Probe, model::*};

// A suggestion may narrow the investigation. Only a complete original contract
// can supply an oracle. Inferred or subjective criteria stay advisory.
pub fn reviews(plan: &Plan, usage: &Usage, prompt: &str, reply: &str) -> Vec<Finding> {
    plan.items.iter().filter(|p|p.kind!=Kind::Subjective).map(|p|{
 let source=if p.origin==Origin::Reply{reply}else{prompt};
 let exact=source.lines().any(|s|s.trim().trim_start_matches("- ").trim_end_matches('.')==p.quote.trim_end_matches('.'));
 let action=match (&p.strategy,Probe::from_text(&p.quote)){
 (Strategy::Welcome,_) if p.origin!=Origin::Inferred=>Probe::Welcome,
 (Strategy::InspectPath,path@(Probe::Path(_)|Probe::Contains(..))) if exact && p.origin!=Origin::Inferred=>path,
 (Strategy::PythonOutput,case@Probe::Output(..)) if exact && p.origin==Origin::Prompt=>case,
 (Strategy::PythonTests,tests@Probe::Tests(_)) if exact && p.origin==Origin::Prompt=>tests,
 _=>Probe::Unsupported
 };
 let tokens=|n:Option<u64>|n.map_or("?".into(),|v|v.to_string());
 Finding{
 category:"Active".into(),claim:None,title:p.quote.clone(),verdict:Verdict::Unknown,
 basis:Basis{method:"Assisted".into(),source:format!("{} · {} · {} in / {} out tokens",usage.provider,usage.model,tokens(usage.input),tokens(usage.output)),state:"Text only".into(),kind:format!("{:?} · {:?}",p.origin,p.kind)},
 explanation:format!("Suggested evidence · {}",p.missing),
 evidence:vec![Evidence{path:Some("Proposed check · a to review".into()),detail:action.command()},Evidence{path:Some(format!("{:?}",p.origin)),detail:p.quote.clone()}],
 limitation:"Model interpretation only. A self-check tests the running Groundtruth binary exclusively.".into()
 }
 }).collect()
}
