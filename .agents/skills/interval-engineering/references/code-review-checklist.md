# Code Review Checklist

Run through this checklist before concluding any task:

- [ ] **No business logic in UI components**: Timer math, transitions, and validation live in Rust / pure services.
- [ ] **No `any` or unsafe casts**: TypeScript compiles with `tsc --noEmit` cleanly.
- [ ] **No `.unwrap()` in runtime Rust paths**: Fallible operations propagate `Result` or handle defaults explicitly.
- [ ] **No lock held across `.await`**: Mutex/RwLock guards are scoped tightly before async operations or IPC emission.
- [ ] **No duplicated logic**: Shared formatting, clamping, and error mapping use single helpers.
- [ ] **No magic numbers**: Default durations, tick intervals, and limits are named constants.
- [ ] **No dead code or unused dependencies**: `eslint`, `clippy`, and `tsc` emit zero warnings/errors.
- [ ] **Error paths tested**: Invalid durations, missing audio files, and corrupted state files degrade gracefully.
