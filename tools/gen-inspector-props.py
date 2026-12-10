#!/usr/bin/env python3
# Writes crates/caspar-panel-inspector/src/command_props.rs from the command
# sources in crates/caspar-commands. Usage, from the repository root:
#   python3 tools/gen-inspector-props.py . > crates/caspar-panel-inspector/src/command_props.rs && cargo fmt -p caspar-panel-inspector
import re,glob,os,sys
root=sys.argv[1]
src=f'{root}/crates/caspar-commands/src'
cmd_rs=open(f'{src}/command.rs').read()
variants=re.findall(r'^    ([A-Za-z]+)\(([A-Za-z]+)\),',cmd_rs,re.M)
def camel(n):
    p=n.split('_'); return p[0]+''.join(x[:1].upper()+x[1:] for x in p[1:])
def snake(n): return re.sub(r'(?<!^)([A-Z])',r'_\1',n).lower()
GET_ALIAS={'loop':'looping','type':'osc_type'}
TY={'&str':'text','String':'text','bool':'bool','i32':'int','f32':'float','&TransformData':'transform','&[String]':'list','&[KeyValueModel]':'kv','Vec<String>':'list','Vec<KeyValueModel>':'kv'}
def parse(s):
    getters={}; setters={}
    for m in re.finditer(r'pub fn ([a-z_0-9]+)\(&self\) -> ([^{]+?)\s*\{',s):
        getters[m.group(1)]=m.group(2).strip()
    for m in re.finditer(r'pub fn set_([a-z_0-9]+)\(&mut self, [a-z_]+: ([^)]+)\)',s):
        setters[m.group(1)]=m.group(2).strip()
    for m in re.finditer(r'(plain|text|text_if_changed)!\(\s*([a-z_0-9]+),\s*set_([a-z_0-9]+),\s*[a-z_0-9]+(?::\s*([a-z0-9]+))?',s):
        kind,g,st,ty=m.groups(); ty=ty if kind=='plain' else '&str'
        getters[g]=ty; setters[st]=ty
    return getters,setters
def arms(getters,setters,recv,mut_recv):
    get=[];set_=[]
    props={}
    for st,ty in setters.items():
        if st=='channel_override': continue
        g=st if st in getters else GET_ALIAS.get(st)
        props[camel(st)]=(g,st,TY.get(ty))
    for g,ty in getters.items():
        if camel(g) not in props and g not in [v[0] for v in props.values()]:
            props[camel(g)]=(g,None,TY.get(ty))
    for p,(g,st,t) in sorted(props.items()):
        if t is None: continue
        if g and g in getters and TY.get(getters[g]):
            gt=TY[getters[g]]
            conv={'text':f'Value::Text({recv}.{g}().to_string())','bool':f'Value::Bool({recv}.{g}())','int':f'Value::Int({recv}.{g}())','float':f'Value::Float({recv}.{g}())','transform':f'Value::Transform(Box::new({recv}.{g}().clone()))','list':f'Value::TextList({recv}.{g}().to_vec())','kv':f'Value::KeyValues(to_panel({recv}.{g}()))'}[gt]
            get.append(f'            "{p}" => {conv},')
        if st:
            conv={'text':f'{mut_recv}.set_{st}(&value.as_text())','bool':f'{mut_recv}.set_{st}(value.as_bool())','int':f'{mut_recv}.set_{st}(value.as_int())','float':f'{mut_recv}.set_{st}(value.as_float())','list':f'{mut_recv}.set_{st}(value.as_text_list())','kv':f'{mut_recv}.set_{st}(to_command(&value.as_key_values()))'}.get(t)
            if conv: set_.append(f'            "{p}" => {{\n                {conv};\n                true\n            }}')
        if t=='transform':
            set_.append(f'            "{p}" => {{\n                if let Value::Transform(t) = value {{\n                    *{mut_recv}.transform_mut() = (**t).clone();\n                }}\n                true\n            }}')
    return get,set_
out=[]
out.append('''//! The Inspector's property names on caspar-commands' [`Command`]: what
//! `cx.get(item, "transitionDuration")` reads and `cx.set` writes. A name is
//! the C++ getter without `get` (`getTransitionDuration()` is
//! `"transitionDuration"`), on the command's own class first and then on
//! `AbstractCommand`.
//!
//! Generated from the command sources by `tools/gen-inspector-props.py`:
//! run it again when a command gains or loses a property.

use caspar_commands::{Command, CommandBase};

use crate::deps::{KeyValue, Value};

/// caspar-commands keeps its own copy of `KeyValueModel` until it is
/// reconciled with caspar-db's; the panel works on caspar-db's.
fn to_panel(rows: &[caspar_commands::KeyValueModel]) -> Vec<KeyValue> {
    rows.iter()
        .map(|r| KeyValue::with_mode(r.key(), r.value(), r.mode(), r.cycle_values()))
        .collect()
}

fn to_command(rows: &[KeyValue]) -> Vec<caspar_commands::KeyValueModel> {
    rows.iter()
        .map(|r| caspar_commands::KeyValueModel::with_mode(&r.key, &r.value, r.mode, &r.cycle_values))
        .collect()
}
''')
bg,bs=parse(open(f'{src}/base.rs').read())
bg['base_channel']='i32'
get,set_=arms(bg,bs,'b','b')
out.append('fn get_base(b: &CommandBase, property: &str) -> Value {\n    match property {\n'+'\n'.join(get)+'\n            _ => Value::None,\n    }\n}\n')
out.append('fn set_base(b: &mut CommandBase, property: &str, value: &Value) -> bool {\n    match property {\n'+'\n'.join(set_)+'\n            _ => false,\n    }\n}\n')
G=[];S=[]
for v,ty in variants:
    f=f'{src}/commands/{snake(ty)}.rs'
    s=open(f).read()
    g,st=parse(s)
    for k in ['new']: g.pop(k,None)
    get,set_=arms(g,st,'c','c')
    if get:
        G.append(f'        Command::{v}(c) => match property {{\n'+'\n'.join(get)+'\n            _ => Value::None,\n        },')
    if set_:
        S.append(f'        Command::{v}(c) => match property {{\n'+'\n'.join(set_)+'\n            _ => false,\n        },')
out.append('''/// The property's value, or [`Value::None`] for a name the command does not have.
pub fn get(command: &Command, property: &str) -> Value {
    #[allow(unreachable_patterns)]
    let own = match command {
'''+'\n'.join(G)+'''
        _ => Value::None,
    };
    match own {
        Value::None => get_base(command.base(), property),
        own => own,
    }
}

/// Writes the property through its setter, so the command's change signals
/// fire as in the C++. False for a name the command does not have.
pub fn set(command: &mut Command, property: &str, value: &Value) -> bool {
    #[allow(unreachable_patterns)]
    let own = match command {
'''+'\n'.join(S)+'''
        _ => false,
    };
    own || set_base(command.base_mut(), property, value)
}
''')
print('\n'.join(out))
