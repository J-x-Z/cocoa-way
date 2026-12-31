//! Private progress from the local controller. Never infer execution from a
//! guest log, and keep the original begin/end bytes for receipt validation.
use std::io::{self, BufRead, BufReader, Read};

use crate::game_session::LIMIT;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum AppStage {
    Validate,
    Disk(u8),
    Stage,
    Provider,
    Boot,
    Active,
    Closing,
}

impl AppStage {
    fn decode(line: &[u8]) -> Option<Self> {
        // See runtime.h. These are the only records stripped from the pipe.
        let value = line.strip_prefix(b"{\"cw_phase\":")?.strip_suffix(b"}\n")?;
        Some(match value {
            b"0" => Self::Validate,
            [i @ b'1'..=b'9'] => Self::Disk((i - b'1') * 10),
            b"10" => Self::Disk(90),
            b"11" => Self::Stage,
            b"12" => Self::Provider,
            b"13" => Self::Boot,
            b"14" => Self::Active,
            b"15" => Self::Closing,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Validate => "validating",
            Self::Disk(_) => "checking_base",
            Self::Stage => "staging",
            Self::Provider => "checking_graphics",
            Self::Boot => "starting_guest",
            Self::Active => "running",
            Self::Closing => "closing",
        }
    }
}

pub(super) fn collect(input: impl Read, mut report: impl FnMut(AppStage)) -> io::Result<Vec<u8>> {
    // No polling or second reader. New controllers send at most 16 short
    // JSON lines, in increasing order, between the two normal records.
    let mut input = BufReader::new(input.take(LIMIT + 16 * 16 + 1));
    let mut bytes = Vec::new();
    let mut last = None;
    let mut lines = 0;
    loop {
        let start = bytes.len();
        if input.read_until(b'\n', &mut bytes)? == 0 {
            return Ok(bytes);
        }
        if lines == 1
            && let Some(step) = AppStage::decode(&bytes[start..])
        {
            if last.is_some_and(|prev| step <= prev) {
                return Err(io::Error::other("Invalid progress order"));
            }
            last = Some(step);
            report(step);
            bytes.truncate(start);
        } else {
            if bytes.len() as u64 > LIMIT {
                return Err(io::Error::other("App receipt too large"));
            }
            lines += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_stage_reports_bounded_steps_and_keeps_the_receipt_intact() {
        let legacy = b"begin\nend\n";
        assert_eq!(collect(&legacy[..], |_| unreachable!()).unwrap(), legacy);
        let mut wire = String::from("begin\n");
        for step in 0..16 {
            wire.push_str(&format!("{{\"cw_phase\":{step}}}\n"));
        }
        wire.push_str("end\n");
        let mut seen = vec![];
        assert_eq!(collect(wire.as_bytes(), |s| seen.push(s)).unwrap(), legacy);
        assert_eq!(seen.len(), 16);
        assert_eq!(seen[1], AppStage::Disk(0));
        assert_eq!(seen[10], AppStage::Disk(90));
        assert_eq!(seen[14], AppStage::Active);
        assert_eq!(seen[15], AppStage::Closing);
    }

    #[test]
    fn app_stage_never_swallows_unknown_or_late_records() {
        for raw in [
            "begin\n{\"cw_phase\":16}\nend\n",
            "begin\n{\"cw_phase\":1,\"extra\":true}\nend\n",
            "begin\nend\n{\"cw_phase\":14}\n",
            "begin\n{\"cw_phase\":14}",
        ] {
            assert_eq!(
                collect(raw.as_bytes(), |_| unreachable!()).unwrap(),
                raw.as_bytes()
            );
        }
        let reversed = b"begin\n{\"cw_phase\":13}\n{\"cw_phase\":2}\nend\n";
        assert!(collect(&reversed[..], |_| {}).is_err());
        assert!(collect(&vec![b'x'; LIMIT as usize + 1][..], |_| {}).is_err());
    }
}

// FVPROV1 3913 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZTk0NWIyZjhjM2MxODI4YmJiNTY5MTM4YzYxNjg0NzJjNzBhOGQ2MDI2NjFmNDM4NTZlNWVhMTU3YjY0MTQyMyIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL21hY2hpbmVzL2FwcF9zdGFnZS5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6ImY3NmQ3OWIyNWU2Yjg4ODNhNGIzZjBlZDM2YjczNGFkZTJlODMzZTIwZjMwZGZlNGJkMDQ5YjBiZWMxYTZkMTg2MWVjN2I0N2YzYTE0YTIzZjQ5ZDhhNGE3Y2MyMWQ0NjcyMzgwMzRjMzgwZjYyNWE5NDFhNTIyOTA0NjExZTA0In1dfV0= FVPROV1-END
