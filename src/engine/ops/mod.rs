//! The operations every surface performs, the same for each: the app, the iPad, and the
//! command line call these, never their own versions, so a sync begun from one behaves as a
//! sync begun from any other, and the files they leave are the same.

pub mod arrange;
pub mod sync;
