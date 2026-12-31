//! A small Server-Sent Events decoder over a byte stream.

use futures::{Stream, StreamExt};

/// Turn a byte stream into the `data:` payloads of its events.
pub fn data_lines<S, B, E>(bytes: S) -> impl Stream<Item = anyhow::Result<String>> + Send + 'static
where
    S: Stream<Item = Result<B, E>> + Send + 'static,
    B: AsRef<[u8]> + Send + 'static,
    E: std::fmt::Display + Send + 'static,
{
    let state = (Box::pin(bytes), Vec::<u8>::new(), std::collections::VecDeque::<String>::new(), false);
    futures::stream::unfold(state, |(mut bytes, mut buf, mut queue, mut ended)| async move {
        loop {
            if let Some(item) = queue.pop_front() {
                return Some((Ok(item), (bytes, buf, queue, ended)));
            }
            if ended {
                return None;
            }
            match bytes.next().await {
                Some(Ok(chunk)) => {
                    buf.extend_from_slice(chunk.as_ref());
                    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = buf.drain(..=pos).collect();
                        let line = String::from_utf8_lossy(&line);
                        let line = line.trim_end_matches(['\n', '\r']);
                        if let Some(d) = line.strip_prefix("data:") {
                            let d = d.trim_start();
                            if d == "[DONE]" {
                                queue.push_back(d.to_string());
                                ended = true;
                                break;
                            }
                            if !d.is_empty() {
                                queue.push_back(d.to_string());
                            }
                        }
                    }
                }
                Some(Err(e)) => {
                    ended = true;
                    return Some((Err(anyhow::anyhow!("stream interrupted: {e}")), (bytes, buf, queue, ended)));
                }
                None => {
                    ended = true;
                    let rest = String::from_utf8_lossy(&buf).to_string();
                    buf.clear();
                    if let Some(d) = rest.trim().strip_prefix("data:") {
                        let d = d.trim();
                        if !d.is_empty() {
                            queue.push_back(d.to_string());
                        }
                    }
                }
            }
        }
    })
}

/// What one provider event means.
#[derive(Debug)]
pub enum Piece {
    Text(String),
    /// Text, and the reply ended normally with it.
    LastText(String),
    /// The reply ended normally.
    End,
    /// The reply hit the token limit: its last line may be half written.
    CutOff,
    Fail(String),
    Skip,
}

/// The reply stopped in the middle (token limit or a dropped connection).
/// The last, unfinished line must not run: `click 51` may have been `click 512 238`.
#[derive(Debug, thiserror::Error)]
#[error("the reply was cut off / la respuesta se cortó")]
pub struct CutOff;

/// Turn provider events into text, noticing replies that never finished.
pub fn text_stream<S, B, E>(bytes: S, parse: fn(&str) -> Piece) -> crate::providers::TextStream
where
    S: Stream<Item = Result<B, E>> + Send + 'static,
    B: AsRef<[u8]> + Send + 'static,
    E: std::fmt::Display + Send + 'static,
{
    let state = (Box::pin(data_lines(bytes)), false, false);
    futures::stream::unfold(state, move |(mut s, mut ended, over)| async move {
        if over {
            return None;
        }
        loop {
            match s.next().await {
                Some(Ok(d)) => match parse(&d) {
                    Piece::Text(t) if !t.is_empty() => return Some((Ok(t), (s, ended, false))),
                    Piece::LastText(t) => return Some((Ok(t), (s, true, false))),
                    Piece::Text(_) | Piece::Skip => {}
                    Piece::End => ended = true,
                    Piece::CutOff => return Some((Err(CutOff.into()), (s, true, true))),
                    Piece::Fail(m) => return Some((Err(anyhow::anyhow!(m)), (s, true, true))),
                },
                Some(Err(e)) => return Some((Err(e), (s, true, true))),
                None if ended => return None,
                None => return Some((Err(CutOff.into()), (s, true, true))),
            }
        }
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn splits_events_across_chunks() {
        let chunks: Vec<Result<Vec<u8>, std::io::Error>> = vec![
            Ok(b"data: {\"a\":1}\n\nda".to_vec()),
            Ok(b"ta: {\"b\":2}\r\n\n: comment\nevent: x\ndata: [DONE]\n".to_vec()),
            Ok(b"data: ignored\n".to_vec()),
        ];
        let out: Vec<String> = data_lines(futures::stream::iter(chunks)).map(|r| r.unwrap()).collect().await;
        assert_eq!(out, vec!["{\"a\":1}", "{\"b\":2}", "[DONE]"]);
    }
}
