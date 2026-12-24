// Executable-only Scarlet entry. No Rust compiler, libc, TLS, or sysroot is
// required to assemble this object. argc/argv arrive in RDI/RSI, RSP aligned to 16.
.section .text._start,"ax",@progbits
.p2align 4
.weak _start
.type _start,@function
.hidden main
.hidden __init_array_start
.hidden __init_array_end
_start:
    xorl %ebp, %ebp
    // envp = argv + argc + 1; auxv follows the envp NULL terminator.
    leaq 8(%rsi,%rdi,8), %rdx
    movq %rdx, %rcx
1:
    addq $8, %rcx
    cmpq $0, -8(%rcx)
    jne 1b
    leaq main(%rip), %r8
    leaq __init_array_start(%rip), %r9
    // The seventh argument goes on the stack, which stays aligned at the call.
    leaq __init_array_end(%rip), %rax
    subq $8, %rsp
    pushq %rax
    // std may live in this executable or in one of its Rust dylibs.
    call __scarlet_start@PLT
    ud2
.size _start, .-_start
.section .note.GNU-stack,"",@progbits
