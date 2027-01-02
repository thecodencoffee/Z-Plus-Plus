
; ABI 1: write all bytes to inherited stdout. Return 0 on success, 3 on I/O failure.
; Handles short writes; never prints compiler data through a format string.
define internal i32 @hydrogen_write_v1(ptr %data, i32 %length) {
entry:
  %written = alloca i32, align 4
  %handle = call ptr @GetStdHandle(i32 -11)
  br label %loop
loop:
  %offset = phi i32 [0, %entry], [%next, %progress]
  %done = icmp eq i32 %offset, %length
  br i1 %done, label %success, label %write
write:
  %remaining = sub i32 %length, %offset
  %position = getelementptr i8, ptr %data, i32 %offset
  %result = call i32 @WriteFile(ptr %handle, ptr %position, i32 %remaining, ptr %written, ptr null)
  %ok = icmp ne i32 %result, 0
  br i1 %ok, label %check, label %failure
check:
  %count = load i32, ptr %written, align 4
  %nonzero = icmp ne i32 %count, 0
  %bounded = icmp ule i32 %count, %remaining
  %valid = and i1 %nonzero, %bounded
  br i1 %valid, label %progress, label %failure
progress:
  %next = add i32 %offset, %count
  br label %loop
success:
  ret i32 0
failure:
  ret i32 3
}
