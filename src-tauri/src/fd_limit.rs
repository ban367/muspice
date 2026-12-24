//! 開けるファイルの数の上限（`RLIMIT_NOFILE`）の引き上げ
//!
//! macOSで、Finder・Dockから起動したアプリの上限（ソフトリミット）は256。フォルダの監視（notify）は、
//! FSEventsが関係のないファイルを閉じてしまう不具合を避けるため、監視するフォルダの数を「上限 ÷ 12」
//! （256なら21個）までに抑える。ライブラリフォルダと、その外の曲のフォルダ（1つずつ監視する）が
//! これを超えると、超えた分は監視できない。起動時に上限を引き上げて、余裕を持たせる（ADR-171）。

/// 上限の値の型（Unixでは、OSの型）
#[cfg(unix)]
pub type Limit = libc::rlim_t;
#[cfg(not(unix))]
pub type Limit = u64;

/// 引き上げる先の上限（macOSで、ハードリミットが無制限の時に設定できる最大。`OPEN_MAX`）
#[cfg(unix)]
const TARGET: Limit = 10_240;

/// 上限を引き上げる（すでに十分なら、何もしない）
///
/// # Returns
/// 引き上げた時は、前の上限と新しい上限
#[cfg(unix)]
pub fn raise() -> std::io::Result<Option<(Limit, Limit)>> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit`は、この関数が持つ、正しく初期化した`rlimit`。呼び出しの間だけ貸す
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let before = limit.rlim_cur;
    // ハードリミットは超えられない
    let target = TARGET.min(limit.rlim_max);
    if before >= target {
        return Ok(None);
    }
    limit.rlim_cur = target;
    // SAFETY: `limit`は、上で読んだ値のソフトリミットだけを変えたもの。呼び出しの間だけ貸す
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Some((before, target)))
}

/// 上限を引き上げる（Unix以外では、何もしない）
#[cfg(not(unix))]
pub fn raise() -> std::io::Result<Option<(Limit, Limit)>> {
    Ok(None)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn soft_limit() -> libc::rlimit {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `limit`は、この関数が持つ、正しく初期化した`rlimit`
        let result = unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) };
        assert_eq!(result, 0);
        limit
    }

    #[test]
    fn test_raise_never_lowers_and_reaches_the_target() {
        let before = soft_limit();

        let raised = raise().expect("failed to raise the open file limit");

        let after = soft_limit();
        assert!(after.rlim_cur >= before.rlim_cur);
        assert!(after.rlim_cur >= TARGET.min(after.rlim_max));
        assert_eq!(after.rlim_max, before.rlim_max);
        // 引き上げた時だけ、前後の値を返す
        match raised {
            Some((from, to)) => {
                assert_eq!(from, before.rlim_cur);
                assert_eq!(to, after.rlim_cur);
            }
            None => assert_eq!(after.rlim_cur, before.rlim_cur),
        }
    }
}
