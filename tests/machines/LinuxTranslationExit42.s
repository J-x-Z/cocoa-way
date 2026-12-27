# Linux x86_64, no libc, interpreter, data, or system calls other than exit(42).
.text
.globl _start
_start:
    movl $60, %eax
    movl $42, %edi
    syscall
