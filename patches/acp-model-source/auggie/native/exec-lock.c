/*
 * Second-stage lock for the reviewed Linux Node entry. This matches
 * process_sandbox::bubblewrap::lock_restricted_stdio_exec: require the inherited
 * first-stage sandbox, validate the native syscall ABI, then synchronize an
 * additional execve/execveat deny filter over the existing Node thread group.
 *
 * This DSO has no libc dependency, constructor, or alternate permissive path.
 * All Linux UAPI constants below are fixed for the two reviewed architectures.
 */
#include "node_api.h"

#if !defined(__linux__)
#error "Auggie exec lock is Linux-only"
#elif defined(__x86_64__)
#define SHIJU_AUDIT_ARCH 0xc000003eU
#define SHIJU_SYS_PRCTL 157L
#define SHIJU_SYS_SECCOMP 317L
#define SHIJU_SYS_EXECVE 59U
#define SHIJU_SYS_EXECVEAT 322U
static long raw_call(long number, long a, long b, long c, long d, long e) {
  register long r10 __asm__("r10") = d;
  register long r8 __asm__("r8") = e;
  long result;
  __asm__ volatile("syscall"
                   : "=a"(result)
                   : "a"(number), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8)
                   : "rcx", "r11", "memory");
  return result;
}
#elif defined(__aarch64__)
#define SHIJU_AUDIT_ARCH 0xc00000b7U
#define SHIJU_SYS_PRCTL 167L
#define SHIJU_SYS_SECCOMP 277L
#define SHIJU_SYS_EXECVE 221U
#define SHIJU_SYS_EXECVEAT 281U
static long raw_call(long number, long a, long b, long c, long d, long e) {
  register long x8 __asm__("x8") = number;
  register long x0 __asm__("x0") = a;
  register long x1 __asm__("x1") = b;
  register long x2 __asm__("x2") = c;
  register long x3 __asm__("x3") = d;
  register long x4 __asm__("x4") = e;
  __asm__ volatile("svc 0"
                   : "+r"(x0)
                   : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4)
                   : "memory", "cc");
  return x0;
}
#else
#error "Auggie exec lock requires Linux x86_64 or aarch64"
#endif

struct shiju_filter {
  uint16_t code;
  uint8_t jt;
  uint8_t jf;
  uint32_t k;
};
struct shiju_program {
  uint16_t len;
  const struct shiju_filter *filter;
};

/* cBPF: LD W ABS, JEQ K, RET K. Kill foreign ABI and the x86 x32 syscall ABI. */
static const struct shiju_filter deny_exec[] = {
    {0x20, 0, 0, 4},
    {0x15, 1, 0, SHIJU_AUDIT_ARCH},
    {0x06, 0, 0, 0x80000000U},
    {0x20, 0, 0, 0},
#if defined(__x86_64__)
    {0x45, 0, 1, 1U << 30},
    {0x06, 0, 0, 0x80000000U},
#endif
    {0x15, 0, 1, SHIJU_SYS_EXECVE},
    {0x06, 0, 0, 0x00050001U}, /* ERRNO | EPERM */
    {0x15, 0, 1, SHIJU_SYS_EXECVEAT},
    {0x06, 0, 0, 0x00050001U},
    {0x06, 0, 0, 0x7fff0000U},
};

static napi_value fail(napi_env env, const char *message) {
  if (napi_throw_error(env, "SHIJU_EXEC_LOCK", message) != napi_ok) {
    napi_fatal_error("shiju-exec-lock", NAPI_AUTO_LENGTH, message,
                     NAPI_AUTO_LENGTH);
  }
  return NULL;
}

static napi_value lock_exec(napi_env env, napi_callback_info info) {
  (void)info;
  /* PR_GET_NO_NEW_PRIVS=39; PR_GET_SECCOMP=21; SECCOMP_MODE_FILTER=2. */
  if (raw_call(SHIJU_SYS_PRCTL, 39, 0, 0, 0, 0) != 1 ||
      raw_call(SHIJU_SYS_PRCTL, 21, 0, 0, 0, 0) != 2) {
    return fail(env,
                "Auggie exec lock requires inherited no_new_privs and seccomp");
  }
  const struct shiju_program program = {
      (uint16_t)(sizeof(deny_exec) / sizeof(deny_exec[0])), deny_exec};
  /* SECCOMP_SET_MODE_FILTER=1; SECCOMP_FILTER_FLAG_TSYNC=1. A positive TID
   * signals incomplete synchronization and must fail just like a negative errno.
   */
  if (raw_call(SHIJU_SYS_SECCOMP, 1, 1, (long)&program, 0, 0) != 0) {
    return fail(env, "Auggie exec lock could not synchronize its seccomp filter");
  }
  napi_value success;
  if (napi_create_int32(env, 0, &success) != napi_ok) {
    return fail(env, "Auggie exec lock could not return its success receipt");
  }
  return success;
}

NAPI_MODULE_INIT() {
  napi_value lock;
  if (napi_create_function(env, "lock", NAPI_AUTO_LENGTH, lock_exec, NULL,
                           &lock) != napi_ok ||
      napi_set_named_property(env, exports, "lock", lock) != napi_ok) {
    return fail(env, "Auggie exec lock could not initialize its Node binding");
  }
  return exports;
}
