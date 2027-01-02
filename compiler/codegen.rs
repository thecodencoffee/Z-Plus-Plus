//! LLVM native backend for Z++ control-flow IR and runtime ABI 2.
use crate::{ir::*, semantic::Callee};
use std::fmt::Write;
mod future;
pub trait Backend {
    fn emit(&self, module: &Module) -> String;
}
pub struct WindowsLlvm;
impl Backend for WindowsLlvm {
    fn emit(&self, module: &Module) -> String {
        emit_native(module, true)
    }
}
pub struct LinuxLlvm;
impl Backend for LinuxLlvm {
    fn emit(&self, module: &Module) -> String {
        emit_native(module, false)
    }
}

fn append_llvm_bytes(text: &mut String, bytes: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in bytes {
        text.push('\\');
        text.push(char::from(HEX[usize::from(byte >> 4)]));
        text.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
}

fn emit_native(module: &Module, windows: bool) -> String {
    let triple = if windows {
        "x86_64-pc-windows-msvc"
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let mut text = format!("; Z++ runtime ABI 2\ntarget triple = \"{triple}\"\n");
    text.push_str(include_str!("../runtime/declarations.ll"));
    if module
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|i| {
            matches!(
                i,
                Instruction::Call(
                    _,
                    Callee::Callback(_) | Callee::Route(_) | Callee::Lookup | Callee::Serve,
                    _,
                    _
                )
            )
        })
    {
        text.push_str("declare dllimport ptr @z_swift_callback_v1(ptr)\ndeclare dllimport ptr @z_swift_lookup_v1(ptr, ptr, ptr, i32)\ndeclare dllimport ptr @z_swift_route_v1(ptr, ptr, ptr, ptr, i32)\ndeclare dllimport ptr @z_swift_serve_v1(ptr, ptr, ptr, i32)\n");
    }
    if module
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i, Instruction::Call(_, Callee::Store(_), _, _)))
    {
        text.push_str("declare dllimport ptr @z_swift_store_v1(i32, ptr, ptr, ptr, i32)\n");
    }
    for version in [1, 2] {
        if module.functions.iter().flat_map(|f| &f.blocks).flat_map(|b| &b.instructions)
            .any(|i| matches!(i, Instruction::Call(_, Callee::InputStream(op), _, _) if input_version(*op) == version))
        {
            text.push_str(&format!("declare dllimport ptr @z_swift_input_v{version}(i32, ptr, ptr, i32)\n"));
        }
    }
    if module
        .functions
        .iter()
        .any(|function| function.asynchronous)
    {
        text.push_str(include_str!("../runtime/future.ll"));
        if module
            .functions
            .iter()
            .flat_map(|f| &f.blocks)
            .flat_map(|b| &b.instructions)
            .any(|i| {
                matches!(
                    i,
                    Instruction::Call(_, Callee::AsyncCallback(_) | Callee::AsyncRoute(_), _, _)
                )
            })
        {
            text.push_str("declare dllimport ptr @z_swift_callback_async_v1(ptr)\ndeclare dllimport ptr @z_swift_route_async_v1(ptr, ptr, ptr, ptr, i32)\n");
        }
        if module.functions.iter().flat_map(|f| &f.blocks).any(|b| {
            matches!(
                b.terminator,
                Terminator::Suspend {
                    callee: crate::semantic::AsyncCallee::ReadChunk,
                    ..
                }
            )
        }) {
            text.push_str("declare dllimport ptr @z_swift_read_async_v1(ptr)\n");
        }
    }
    if !windows {
        text = text.replace("dllimport ", "");
    }
    for (f, function) in module.functions.iter().enumerate() {
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let Instruction::Constant(r, Constant::Number(s) | Constant::Text(s), _) =
                    instruction
                {
                    let bytes = s.as_bytes();
                    write!(
                        text,
                        "@c{f}_{r} = private unnamed_addr constant [{} x i8] c\"",
                        bytes.len()
                    )
                    .expect("writing to String cannot fail");
                    append_llvm_bytes(&mut text, bytes);
                    text.push_str("\"\n");
                }
            }
        }
    }
    for (f, function) in module.functions.iter().enumerate() {
        if function.asynchronous {
            future::emit(&mut text, f, function);
            continue;
        }
        let parameters = (0..function.parameters)
            .map(|i| format!("ptr %p{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        text.push_str(&format!(
            "define ptr @function{f}({parameters}) {{\nentry:\n  call void @z_enter(i32 {})\n",
            function.line
        ));
        for slot in 0..function.slots {
            text.push_str(&format!(
                "  %slot{slot} = alloca ptr, align 8\n  store ptr null, ptr %slot{slot}\n"
            ));
        }
        for p in 0..function.parameters {
            text.push_str(&format!(
                "  %arg{p} = call ptr @z_retain(ptr %p{p})\n  store ptr %arg{p}, ptr %slot{p}\n"
            ));
        }
        // Fixed argument buffers live in the entry block, never grow the stack in loops.
        for block in &function.blocks {
            for instruction in &block.instructions {
                match instruction {
                    Instruction::Call(r, Callee::Builtin(_), args, _)
                    | Instruction::List(r, args, _)
                        if !args.is_empty() =>
                    {
                        text.push_str(&format!(
                            "  %args{r} = alloca [{} x ptr], align 8\n",
                            args.len()
                        ))
                    }
                    _ => {}
                }
            }
        }
        text.push_str("  br label %b0\n");
        let mut scratch = 0;
        for (b, block) in function.blocks.iter().enumerate() {
            text.push_str(&format!("b{b}:\n"));
            for instruction in &block.instructions {
                match instruction {
                    Instruction::Load(r, slot) => {
                        text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  %r{r} = call ptr @z_retain(ptr %s{scratch})\n"));
                        scratch += 1;
                    }
                    Instruction::Store(slot, r) => {
                        text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  call void @z_drop(ptr %s{scratch})\n  store ptr %r{r}, ptr %slot{slot}\n"));
                        scratch += 1;
                    }
                    Instruction::Clear(slot) => {
                        text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  call void @z_drop(ptr %s{scratch})\n  store ptr null, ptr %slot{slot}\n"));
                        scratch += 1;
                    }
                    Instruction::Drop(r) => {
                        text.push_str(&format!("  call void @z_drop(ptr %r{r})\n"))
                    }
                    Instruction::Phi(r, inputs) => text.push_str(&format!(
                        "  %r{r} = phi ptr {}\n",
                        inputs
                            .iter()
                            .map(|(r, b)| format!("[ %r{r}, %b{b} ]"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                    Instruction::Next(r, iterator, item, line) => {
                        text.push_str(&format!("  %it{r} = load ptr, ptr %slot{iterator}\n  %old{r} = load ptr, ptr %slot{item}\n  call void @z_drop(ptr %old{r})\n  %ready{r} = call i32 @z_next(ptr %it{r}, ptr %slot{item}, i32 {line})\n  %r{r} = call ptr @z_bool(i32 %ready{r})\n"));
                    }
                    _ => emit_value(&mut text, f, instruction, &mut scratch, |reg| {
                        format!("%r{reg}")
                    }),
                }
            }
            match &block.terminator {
                Terminator::Jump(target) => text.push_str(&format!("  br label %b{target}\n")),
                Terminator::Branch(r, yes, no, line) => {
                    text.push_str(&format!("  %s{scratch} = call i32 @z_truth(ptr %r{r}, i32 {line})\n  call void @z_drop(ptr %r{r})\n  %test{b} = icmp ne i32 %s{scratch}, 0\n  br i1 %test{b}, label %b{yes}, label %b{no}\n"));
                    scratch += 1;
                }
                Terminator::Return(r) => {
                    for slot in 0..function.slots {
                        text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  call void @z_drop(ptr %s{scratch})\n"));
                        scratch += 1;
                    }
                    text.push_str(&format!("  call void @z_leave()\n  ret ptr %r{r}\n"));
                }
                Terminator::Suspend { .. } => unreachable!("synchronous function cannot suspend"),
                Terminator::Unreachable => text.push_str("  unreachable\n"),
            }
        }
        text.push_str("}\n");
    }
    text.push_str(if windows {
        "define void @zpp_entry"
    } else {
        "define i32 @main"
    });
    text.push_str("() noreturn {\nentry:\n  %result = call ptr @function0()\n  call void @z_drop(ptr %result)\n  call void @z_exit(i32 0)\n  unreachable\n}\n");
    text
}

fn input_version(op: u32) -> u32 {
    if op < 4 { 1 } else { 2 }
}

// Both calling conventions use the same ABI 2 operations. Only the source
// of borrowed operands and the destination ownership differ.
fn emit_value(
    text: &mut String,
    f: usize,
    instruction: &Instruction,
    scratch: &mut usize,
    mut reg: impl FnMut(Register) -> String,
) {
    match instruction {
                Instruction::Constant(r,value,line)=>match value{Constant::Number(s)|Constant::Text(s)=>text.push_str(&format!("  %r{r} = call ptr @{}(ptr @c{f}_{r}, i64 {}, i32 {line})\n",if matches!(value,Constant::Number(_)){"z_number"}else{"z_text"},s.len())),Constant::Boolean(v)=>text.push_str(&format!("  %r{r} = call ptr @z_bool(i32 {})\n",u32::from(*v))),Constant::Nothing=>text.push_str(&format!("  %r{r} = call ptr @z_retain(ptr null)\n"))},
                Instruction::Unary(r,op,a,line)=>text.push_str(&format!("  %r{r} = call ptr @z_unary(i32 {}, ptr {}, i32 {line})\n",*op as u32,reg(*a))),
                Instruction::Binary(r,op,a,c,line)=>text.push_str(&format!("  %r{r} = call ptr @z_binary(i32 {}, ptr {}, ptr {}, i32 {line})\n",*op as u32,reg(*a),reg(*c))),
                Instruction::Call(r,Callee::Store(op),args,line)=>{
                    let mut arg=|i:usize|args.get(i).map_or("null".to_owned(),|a|reg(*a));
                    text.push_str(&format!("  %r{r} = call ptr @z_swift_store_v1(i32 {}, ptr {}, ptr {}, ptr {}, i32 {line})\n",*op as u32,arg(0),arg(1),arg(2)))
                },
                Instruction::Call(r,Callee::InputStream(op),args,line)=>{
                    let mut arg=|i:usize|args.get(i).map_or("null".to_owned(),|a|reg(*a));
                    let version = input_version(*op);
                    text.push_str(&format!("  %r{r} = call ptr @z_swift_input_v{version}(i32 {op}, ptr {}, ptr {}, i32 {line})\n",arg(0),arg(1)))
                },
                Instruction::Call(r,Callee::AsyncCallback(id),_,_)=>text.push_str(&format!("  %r{r} = call ptr @z_swift_callback_async_v1(ptr @function{id})\n")),
                Instruction::Call(r,Callee::AsyncRoute(id),args,line)=>text.push_str(&format!("  %r{r} = call ptr @z_swift_route_async_v1(ptr {}, ptr {}, ptr @function{id}, ptr {}, i32 {line})\n",reg(args[0]),reg(args[1]),args.get(2).map_or("null".to_owned(),|a|reg(*a)))) ,
                Instruction::Call(r,Callee::Callback(id),_,_)=>text.push_str(&format!("  %r{r} = call ptr @z_swift_callback_v1(ptr @function{id})\n")),
                Instruction::Call(r,Callee::Route(id),args,line)=>text.push_str(&format!("  %r{r} = call ptr @z_swift_route_v1(ptr {}, ptr {}, ptr @function{id}, ptr {}, i32 {line})\n",reg(args[0]),reg(args[1]),args.get(2).map_or("null".to_owned(),|a|reg(*a)))),
                Instruction::Call(r,Callee::Lookup,args,line)=>text.push_str(&format!("  %r{r} = call ptr @z_swift_lookup_v1(ptr {}, ptr {}, ptr {}, i32 {line})\n",reg(args[0]),reg(args[1]),reg(args[2]))),
                Instruction::Call(r,Callee::Serve,args,line)=>text.push_str(&format!("  %r{r} = call ptr @z_swift_serve_v1(ptr {}, ptr {}, ptr {}, i32 {line})\n",reg(args[0]),reg(args[1]),args.get(2).map_or("null".to_owned(),|a|reg(*a)))),
                Instruction::Call(r,Callee::User(id),args,_)=>{let args=args.iter().map(|a|format!("ptr {}",reg(*a))).collect::<Vec<_>>().join(", ");text.push_str(&format!("  %r{r} = call ptr @function{id}({args})\n"));},
                Instruction::Call(r,Callee::Builtin(_),args,_)|Instruction::List(r,args,_)=>{
                    for (i,a) in args.iter().enumerate(){text.push_str(&format!("  %s{scratch} = getelementptr [{} x ptr], ptr %args{r}, i64 0, i64 {i}\n  store ptr {}, ptr %s{scratch}\n",args.len(),reg(*a)));*scratch+=1;}
                    let pointer=if args.is_empty(){"null".to_owned()}else{format!("%args{r}")};
                    match instruction{Instruction::Call(_,Callee::Builtin(builtin),_,line)=>text.push_str(&format!("  %r{r} = call ptr @z_builtin(i32 {}, ptr {pointer}, i64 {}, i32 {line})\n",*builtin as u32,args.len())),Instruction::List(_,_,line)=>text.push_str(&format!("  %r{r} = call ptr @z_list(ptr {pointer}, i64 {}, i32 {line})\n",args.len())),_=>unreachable!()}
                },
                Instruction::Item(r,c,i,line)=>text.push_str(&format!("  %r{r} = call ptr @z_item(ptr {}, ptr {}, i32 {line})\n",reg(*c),reg(*i))),
                Instruction::SetItem(r,c,i,v,line)=>text.push_str(&format!("  %r{r} = call ptr @z_set_item(ptr {}, ptr {}, ptr {}, i32 {line})\n",reg(*c),reg(*i),reg(*v))),
                Instruction::Print(r,line)=>text.push_str(&format!("  call void @z_print(ptr {}, i32 {line})\n",reg(*r))),
                Instruction::Boolean(r,a,line)=>{text.push_str(&format!("  %s{scratch} = call i32 @z_truth(ptr {}, i32 {line})\n  %r{r} = call ptr @z_bool(i32 %s{scratch})\n",reg(*a)));*scratch+=1;},
                    Instruction::Iterator(r,value,line)=>text.push_str(&format!("  %r{r} = call ptr @z_iterator(ptr {}, i32 {line})\n",reg(*value))),
        _=>unreachable!("ownership instruction handled by the function emitter"),
    }
}

#[cfg(test)]
mod tests {
    use super::append_llvm_bytes;

    #[test]
    fn llvm_byte_escapes_match_the_previous_format_for_every_byte() {
        let bytes: Vec<u8> = (u8::MIN..=u8::MAX).collect();
        let expected: String = bytes.iter().map(|byte| format!("\\{byte:02X}")).collect();
        let mut output = String::from("prefix");
        append_llvm_bytes(&mut output, &[]);
        assert_eq!(output, "prefix");
        append_llvm_bytes(&mut output, &bytes);
        assert_eq!(&output["prefix".len()..], expected);
    }
}
