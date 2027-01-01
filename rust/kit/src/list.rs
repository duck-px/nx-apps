//! A cursor in a list with a window of rows.
#[derive(Default, Clone, Debug)]
pub struct List {
    pub at: usize,
    pub top: usize,
}
impl List {
    /// Moves by `by`; a single step past the end goes round.
    pub fn go(&mut self, by: isize, len: usize) {
        if len == 0 {
            *self = List::default();
            return;
        }
        let last = len as isize - 1;
        let to = self.at as isize + by;
        self.at = if by.abs() == 1 && to < 0 {
            last
        } else if by.abs() == 1 && to > last {
            0
        } else {
            to.clamp(0, last)
        } as usize;
    }
    /// The first row to draw, so that the cursor is among `rows`, with one more row ahead when there is one.
    pub fn window(&mut self, rows: usize, len: usize) -> usize {
        self.at = self.at.min(len.saturating_sub(1));
        let pad = usize::from(rows > 4);
        if self.at < self.top + pad {
            self.top = self.at.saturating_sub(pad);
        }
        if self.at + pad >= self.top + rows {
            self.top = self.at + pad + 1 - rows;
        }
        self.top = self.top.min(len.saturating_sub(rows));
        self.top
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walk() {
        let mut l = List::default();
        l.go(-1, 20);
        assert_eq!((l.at, l.window(5, 20)), (19, 15));
        l.go(1, 20);
        assert_eq!((l.at, l.window(5, 20)), (0, 0));
        l.go(10, 20);
        assert_eq!((l.at, l.window(5, 20)), (10, 7));
        l.go(100, 20);
        assert_eq!(l.at, 19);
        l.window(5, 3);
        assert_eq!((l.at, l.top), (2, 0));
        l.go(1, 0);
        assert_eq!(l.at, 0);
    }
}
