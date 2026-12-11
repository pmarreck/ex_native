//! What the programs that check ExNative's parser share and the parser
//! does not need: corpora, the oracle's recorded frames, and the warnings
//! comparison over a run. Kept here, out of the parser crate, so that
//! editing it does not change the sources the compiler is built from.

pub mod corpus;
pub mod frames;
pub mod recorded_warnings;
