//! LLVM native backend for Z++ control-flow IR and runtime ABI 2.
use crate::{ir::*, semantic::Callee};
pub trait Backend {
    fn emit(&self, module: &Module) -> String;
}
pub struct WindowsLlvm;
impl Backend for WindowsLlvm {
    fn emit(&self, module: &Module) -> String {
        let mut text =
            String::from("; Z++ runtime ABI 2\ntarget triple = \"x86_64-pc-windows-msvc\"\n");
        text.push_str(include_str!("../runtime/declarations.ll"));
        for (f, function) in module.functions.iter().enumerate() {
            for block in &function.blocks {
                for instruction in &block.instructions {
                    if let Instruction::Constant(r, Constant::Number(s) | Constant::Text(s), _) =
                        instruction
                    {
                        let bytes = s.as_bytes();
                        let escaped = bytes
                            .iter()
                            .map(|b| format!("\\{b:02X}"))
                            .collect::<String>();
                        text.push_str(&format!(
                            "@c{f}_{r} = private unnamed_addr constant [{} x i8] c\"{escaped}\"\n",
                            bytes.len()
                        ));
                    }
                }
            }
        }
        for (f, function) in module.functions.iter().enumerate() {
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
                    match instruction{
                Instruction::Constant(r,value,line)=>match value{Constant::Number(s)|Constant::Text(s)=>text.push_str(&format!("  %r{r} = call ptr @{}(ptr @c{f}_{r}, i64 {}, i32 {line})\n",if matches!(value,Constant::Number(_)){"z_number"}else{"z_text"},s.len())),Constant::Boolean(v)=>text.push_str(&format!("  %r{r} = call ptr @z_bool(i32 {})\n",u32::from(*v))),Constant::Nothing=>text.push_str(&format!("  %r{r} = call ptr @z_retain(ptr null)\n"))},
                Instruction::Load(r,slot)=>{text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  %r{r} = call ptr @z_retain(ptr %s{scratch})\n"));scratch+=1;},
                Instruction::Store(slot,r)=>{text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  call void @z_drop(ptr %s{scratch})\n  store ptr %r{r}, ptr %slot{slot}\n"));scratch+=1;},
                Instruction::Clear(slot)=>{text.push_str(&format!("  %s{scratch} = load ptr, ptr %slot{slot}\n  call void @z_drop(ptr %s{scratch})\n  store ptr null, ptr %slot{slot}\n"));scratch+=1;},
                Instruction::Drop(r)=>text.push_str(&format!("  call void @z_drop(ptr %r{r})\n")),
                Instruction::Unary(r,op,a,line)=>text.push_str(&format!("  %r{r} = call ptr @z_unary(i32 {}, ptr %r{a}, i32 {line})\n",*op as u32)),
                Instruction::Binary(r,op,a,c,line)=>text.push_str(&format!("  %r{r} = call ptr @z_binary(i32 {}, ptr %r{a}, ptr %r{c}, i32 {line})\n",*op as u32)),
                Instruction::Call(r,Callee::User(id),args,_)=>{let args=args.iter().map(|a|format!("ptr %r{a}")).collect::<Vec<_>>().join(", ");text.push_str(&format!("  %r{r} = call ptr @function{id}({args})\n"));},
                Instruction::Call(r,Callee::Builtin(_),args,_)|Instruction::List(r,args,_)=>{
                    for (i,a) in args.iter().enumerate(){text.push_str(&format!("  %s{scratch} = getelementptr [{} x ptr], ptr %args{r}, i64 0, i64 {i}\n  store ptr %r{a}, ptr %s{scratch}\n",args.len()));scratch+=1;}
                    let pointer=if args.is_empty(){"null".to_owned()}else{format!("%args{r}")};
                    match instruction{Instruction::Call(_,Callee::Builtin(builtin),_,line)=>text.push_str(&format!("  %r{r} = call ptr @z_builtin(i32 {}, ptr {pointer}, i64 {}, i32 {line})\n",*builtin as u32,args.len())),Instruction::List(_,_,line)=>text.push_str(&format!("  %r{r} = call ptr @z_list(ptr {pointer}, i64 {}, i32 {line})\n",args.len())),_=>unreachable!()}
                },
                Instruction::Item(r,c,i,line)=>text.push_str(&format!("  %r{r} = call ptr @z_item(ptr %r{c}, ptr %r{i}, i32 {line})\n")),
                Instruction::SetItem(r,c,i,v,line)=>text.push_str(&format!("  %r{r} = call ptr @z_set_item(ptr %r{c}, ptr %r{i}, ptr %r{v}, i32 {line})\n")),
                Instruction::Print(r,line)=>text.push_str(&format!("  call void @z_print(ptr %r{r}, i32 {line})\n")),
                Instruction::Boolean(r,a,line)=>{text.push_str(&format!("  %s{scratch} = call i32 @z_truth(ptr %r{a}, i32 {line})\n  %r{r} = call ptr @z_bool(i32 %s{scratch})\n"));scratch+=1;},
                    Instruction::Phi(r,inputs)=>text.push_str(&format!("  %r{r} = phi ptr {}\n",inputs.iter().map(|(r,b)|format!("[ %r{r}, %b{b} ]")).collect::<Vec<_>>().join(", "))),
                    Instruction::Iterator(r,value,line)=>text.push_str(&format!("  %r{r} = call ptr @z_iterator(ptr %r{value}, i32 {line})\n")),
                    Instruction::Next(r,iterator,item,line)=>{
                        text.push_str(&format!("  %it{r} = load ptr, ptr %slot{iterator}\n  %old{r} = load ptr, ptr %slot{item}\n  call void @z_drop(ptr %old{r})\n  %ready{r} = call i32 @z_next(ptr %it{r}, ptr %slot{item}, i32 {line})\n  %r{r} = call ptr @z_bool(i32 %ready{r})\n"));
                    }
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
                    Terminator::Unreachable => text.push_str("  unreachable\n"),
                }
            }
            text.push_str("}\n");
        }
        text.push_str("define void @zpp_entry() noreturn {\nentry:\n  %result = call ptr @function0()\n  call void @z_drop(ptr %result)\n  call void @z_exit(i32 0)\n  unreachable\n}\n");
        text
    }
}
