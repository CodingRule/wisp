//! The ad-block matcher, hand-written in x86-64 assembly (Win64 ABI).
//!
//! This runs once for every network request any page makes, so it is the one
//! path in the shell where instruction count matters. It never allocates and
//! never leaves the caller's stack.
//!
//!   wisp_hash         FNV-1a over UTF-16 units, ASCII-lowercased
//!   wisp_host_span    finds the host inside a URL
//!   wisp_blocked      checks a host and each parent domain against a sorted
//!                     table of hashes (binary search)
//!   wisp_url_blocked  the three above, chained

use core::arch::global_asm;

global_asm!(
    r#"
    .text

    // u64 wisp_hash(const u16 *p /*rcx*/, usize len /*rdx*/)
    .globl wisp_hash
wisp_hash:
    mov     rax, 0xcbf29ce484222325
    mov     r8,  0x100000001b3
    test    rdx, rdx
    jz      .Lh_done
.Lh_loop:
    movzx   r9d, word ptr [rcx]
    lea     r10d, [r9 - 65]
    cmp     r10d, 26
    jae     .Lh_mix
    or      r9d, 32
.Lh_mix:
    xor     rax, r9
    imul    rax, r8
    add     rcx, 2
    dec     rdx
    jnz     .Lh_loop
.Lh_done:
    ret

    // const u16 *wisp_host_span(const u16 *url /*rcx*/, usize len /*rdx*/, usize *out_len /*r8*/)
    .globl wisp_host_span
wisp_host_span:
    lea     r9, [rcx + rdx*2]
    mov     r10, rcx
.Ls_scheme:
    lea     r11, [r10 + 6]
    cmp     r11, r9
    ja      .Ls_none
    movzx   eax, word ptr [r10]
    cmp     eax, 58
    je      .Ls_colon
    cmp     eax, 47
    je      .Ls_none
    add     r10, 2
    jmp     .Ls_scheme
.Ls_colon:
    cmp     word ptr [r10 + 2], 47
    jne     .Ls_none
    cmp     word ptr [r10 + 4], 47
    jne     .Ls_none
    add     r10, 6
    mov     rax, r10
    mov     rcx, r10
.Ls_auth:
    cmp     rcx, r9
    jae     .Ls_auth_end
    movzx   r11d, word ptr [rcx]
    cmp     r11d, 47
    je      .Ls_auth_end
    cmp     r11d, 63
    je      .Ls_auth_end
    cmp     r11d, 35
    je      .Ls_auth_end
    cmp     r11d, 64
    jne     .Ls_auth_next
    lea     rax, [rcx + 2]
.Ls_auth_next:
    add     rcx, 2
    jmp     .Ls_auth
.Ls_auth_end:
    mov     r10, rax
.Ls_port:
    cmp     r10, rcx
    jae     .Ls_done
    cmp     word ptr [r10], 58
    je      .Ls_done
    add     r10, 2
    jmp     .Ls_port
.Ls_done:
    sub     r10, rax
    shr     r10, 1
    mov     qword ptr [r8], r10
    ret
.Ls_none:
    xor     eax, eax
    mov     qword ptr [r8], 0
    ret

    // u32 wisp_blocked(const u16 *host /*rcx*/, usize len /*rdx*/, const u64 *table /*r8*/, usize n /*r9*/)
    .globl wisp_blocked
wisp_blocked:
    push    rbx
    push    rsi
    push    rdi
    push    r12
    push    r13
    mov     rsi, rcx
    lea     rdi, [rcx + rdx*2]
    mov     r12, r8
    mov     r13, r9
    test    r9, r9
    jz      .Lb_no
.Lb_suffix:
    mov     rdx, rdi
    sub     rdx, rsi
    shr     rdx, 1
    jz      .Lb_no
    mov     rcx, rsi
    call    wisp_hash
    xor     r8d, r8d
    mov     r9, r13
.Lb_search:
    cmp     r8, r9
    jae     .Lb_advance
    lea     r10, [r8 + r9]
    shr     r10, 1
    mov     r11, qword ptr [r12 + r10*8]
    cmp     r11, rax
    je      .Lb_yes
    jb      .Lb_right
    mov     r9, r10
    jmp     .Lb_search
.Lb_right:
    lea     r8, [r10 + 1]
    jmp     .Lb_search
.Lb_advance:
    cmp     rsi, rdi
    jae     .Lb_no
    movzx   ebx, word ptr [rsi]
    add     rsi, 2
    cmp     ebx, 46
    jne     .Lb_advance
    jmp     .Lb_suffix
.Lb_no:
    xor     eax, eax
    jmp     .Lb_ret
.Lb_yes:
    mov     eax, 1
.Lb_ret:
    pop     r13
    pop     r12
    pop     rdi
    pop     rsi
    pop     rbx
    ret

    // u32 wisp_url_blocked(const u16 *url /*rcx*/, usize len /*rdx*/, const u64 *table /*r8*/, usize n /*r9*/)
    .globl wisp_url_blocked
wisp_url_blocked:
    sub     rsp, 24
    mov     qword ptr [rsp + 8], r8
    mov     qword ptr [rsp + 16], r9
    mov     r8, rsp
    call    wisp_host_span
    test    rax, rax
    jz      .Lu_no
    mov     rcx, rax
    mov     rdx, qword ptr [rsp]
    mov     r8, qword ptr [rsp + 8]
    mov     r9, qword ptr [rsp + 16]
    add     rsp, 24
    jmp     wisp_blocked
.Lu_no:
    add     rsp, 24
    xor     eax, eax
    ret
"#
);

unsafe extern "C" {
    pub fn wisp_hash(p: *const u16, len: usize) -> u64;
    pub fn wisp_host_span(url: *const u16, len: usize, out_len: *mut usize) -> *const u16;
    #[allow(dead_code)]
    pub fn wisp_blocked(host: *const u16, len: usize, table: *const u64, n: usize) -> u32;
    pub fn wisp_url_blocked(url: *const u16, len: usize, table: *const u64, n: usize) -> u32;
}

/// Hash a host the same way the matcher does.
pub fn hash_str(s: &str) -> u64 {
    let w: Vec<u16> = s.encode_utf16().collect();
    unsafe { wisp_hash(w.as_ptr(), w.len()) }
}

/// Host part of a URL, lowercased. Empty when the URL has no authority.
pub fn host_of(url: &str) -> String {
    let w: Vec<u16> = url.encode_utf16().collect();
    let mut len = 0usize;
    let p = unsafe { wisp_host_span(w.as_ptr(), w.len(), &mut len) };
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { core::slice::from_raw_parts(p, len) };
    String::from_utf16_lossy(s).to_ascii_lowercase()
}

/// Build the sorted hash table the matcher searches. Accepts plain domain
/// lists and hosts-file lines ("0.0.0.0 ads.example.com").
pub fn build_table(lists: &[&str]) -> Vec<u64> {
    let mut t = Vec::new();
    for list in lists {
        for line in list.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some(host) = line.split_whitespace().last() else { continue };
            if host.contains('.') && !host.contains('/') && host != "0.0.0.0" && host != "127.0.0.1" {
                t.push(hash_str(host));
            }
        }
    }
    t.sort_unstable();
    t.dedup();
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv(s: &str) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for c in s.encode_utf16() {
            let c = if (65..91).contains(&c) { c | 32 } else { c };
            h = (h ^ c as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    fn blocked(url: &str, t: &[u64]) -> bool {
        let w: Vec<u16> = url.encode_utf16().collect();
        unsafe { wisp_url_blocked(w.as_ptr(), w.len(), t.as_ptr(), t.len()) != 0 }
    }

    #[test]
    fn hash_matches_reference() {
        for s in ["", "a", "DoubleClick.NET", "ads.example.com", "x.y.z.co.uk"] {
            assert_eq!(hash_str(s), fnv(s), "{s}");
        }
        assert_eq!(hash_str("ABC.com"), hash_str("abc.COM"));
    }

    #[test]
    fn host_parsing() {
        assert_eq!(host_of("https://Example.com/a/b?c#d"), "example.com");
        assert_eq!(host_of("http://user:pw@host.net:8080/x"), "host.net");
        assert_eq!(host_of("https://a.b.c"), "a.b.c");
        assert_eq!(host_of("https://a.b.c?q=http://x.y/"), "a.b.c");
        assert_eq!(host_of("wss://s.io:443"), "s.io");
        assert_eq!(host_of("about:blank"), "");
        assert_eq!(host_of("data:text/html,<a href=http://x.y>"), "");
        assert_eq!(host_of("/relative/path://x"), "");
        assert_eq!(host_of(""), "");
        assert_eq!(host_of("a:"), "");
    }

    #[test]
    fn matching() {
        let t = build_table(&["doubleclick.net\n# c\n0.0.0.0 ads.example.com\ntracker.io # x\n\n"]);
        assert_eq!(t.len(), 3);
        assert!(blocked("https://doubleclick.net/x", &t));
        assert!(blocked("https://AD.G.DoubleClick.net/pagead?x=1", &t));
        assert!(blocked("https://ads.example.com:443/", &t));
        assert!(blocked("wss://a.tracker.io", &t));
        assert!(!blocked("https://example.com/ads.example.com", &t));
        assert!(!blocked("https://notdoubleclick.net/", &t));
        assert!(!blocked("https://doubleclick.net.evil.org/", &t));
        assert!(!blocked("https://example.org/?u=https://doubleclick.net/", &t));
        assert!(!blocked("about:blank", &t));
        assert!(!blocked("https://doubleclick.net/", &[]));
    }

    #[test]
    fn big_table() {
        let list: String = (0..5000).map(|i| format!("h{i}.example{}.com\n", i % 97)).collect();
        let t = build_table(&[&list]);
        for i in (0..5000).step_by(37) {
            assert!(blocked(&format!("https://cdn.h{i}.example{}.com/a.js", i % 97), &t));
            assert!(!blocked(&format!("https://h{i}.example{}.org/a.js", i % 97), &t));
        }
    }
}
