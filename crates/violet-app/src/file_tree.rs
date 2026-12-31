use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use violet_workspace::{Cancel, Entry};

pub(super) struct Folder {
    pub token: Cancel,
    pub children: Vec<Entry>,
    pub loading: bool,
}

impl Folder {
    pub fn replace(&mut self, entries: Vec<Entry>, done: bool) -> bool {
        // A content notification often has no effect on the file tree.
        // Bound the comparison so a huge directory cannot stall the UI.
        if self.loading != done && entries.len() <= 2048 && self.children == entries {
            return false;
        }
        self.children = entries;
        self.loading = !done;
        true
    }
}

// A run ends at the next expanded directory. A flat directory needs one
// run regardless of how many files it contains. Depth zero denotes a root.
struct Run {
    row: usize,
    parent: PathBuf,
    depth: usize,
    first_child: usize,
}

#[derive(Default)]
pub(super) struct FileTree {
    runs: Vec<Run>,
    pub len: usize,
}

impl FileTree {
    pub fn rebuild(&mut self, roots: &[PathBuf], folders: &HashMap<PathBuf, Folder>) {
        self.runs.clear();
        self.len = 0;
        // Group expanded paths once, including when several roots overlap.
        let mut children: HashMap<&Path, Vec<&Path>> = HashMap::new();
        for path in folders.keys() {
            if let Some(parent) = path.parent() {
                children.entry(parent).or_default().push(path);
            }
        }
        for paths in children.values_mut() {
            paths.sort_unstable_by_key(|path| path.file_name());
        }
        for root in roots {
            self.push(root, 0, 0, 1);
            self.expand(root, 1, folders, &children);
        }
    }

    fn push(&mut self, parent: &Path, depth: usize, first_child: usize, count: usize) {
        if count == 0 {
            return;
        }
        self.runs.push(Run {
            row: self.len,
            parent: parent.into(),
            depth,
            first_child,
        });
        self.len += count;
    }

    fn expand(
        &mut self,
        parent: &Path,
        depth: usize,
        folders: &HashMap<PathBuf, Folder>,
        children: &HashMap<&Path, Vec<&Path>>,
    ) {
        let Some(folder) = folders.get(parent) else {
            return;
        };
        let mut first = 0;
        // Both the preview batch and the final listing put directories first.
        let directories = folder.children.partition_point(|entry| entry.dir);
        for &path in children.get(parent).into_iter().flatten() {
            let Some(name) = path.file_name() else {
                continue;
            };
            let Ok(index) = folder.children[..directories]
                .binary_search_by(|entry| entry.name.as_os_str().cmp(name))
            else {
                continue;
            };
            self.push(parent, depth, first, index + 1 - first);
            self.expand(path, depth + 1, folders, children);
            first = index + 1;
        }
        self.push(parent, depth, first, folder.children.len() - first);
    }

    pub fn root_row(&self, path: &Path) -> Option<usize> {
        self.runs
            .iter()
            .find(|r| r.depth == 0 && r.parent == path)
            .map(|r| r.row)
    }
    pub fn locate(&self, path: &Path, folders: &HashMap<PathBuf, Folder>) -> Option<usize> {
        let parent = path.parent()?;
        let name = path.file_name()?;
        let entries = &folders.get(parent)?.children;
        let first = entries.partition_point(|entry| entry.dir);
        let index = first
            + entries[first..]
                .binary_search_by(|entry| entry.name.as_os_str().cmp(name))
                .ok()?;
        self.runs
            .iter()
            .rev()
            .find(|r| r.depth != 0 && r.parent == parent && r.first_child <= index)
            .map(|r| r.row + index - r.first_child)
    }
    pub fn row(&self, index: usize, folders: &HashMap<PathBuf, Folder>) -> (PathBuf, bool, usize) {
        let run = &self.runs[self.runs.partition_point(|run| run.row <= index) - 1];
        if run.depth == 0 {
            return (run.parent.clone(), true, 0);
        }
        let entry = &folders[&run.parent].children[run.first_child + index - run.row];
        (run.parent.join(&entry.name), entry.dir, run.depth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_rescan_preserves_rows_until_names_or_state_change() {
        let entry = |name: &str, dir| {
            vec![Entry {
                name: name.into(),
                dir,
            }]
        };
        let mut folder = Folder {
            children: vec![],
            token: Cancel::default(),
            loading: true,
        };
        assert!(folder.replace(vec![], true));
        assert!(!folder.replace(vec![], true));
        assert!(folder.replace(entry("课.md", false), true));
        assert!(!folder.replace(entry("课.md", false), true));
        assert!(folder.replace(entry("课.md", true), true));
        assert!(folder.replace(entry("课表", true), false));
        assert!(folder.loading);
        assert!(folder.replace(entry("课表", true), true));
        assert!(!folder.loading);
    }

    #[test]
    fn nested_rows_keep_siblings_and_roots_after_collapse() {
        let folder = |names: &[(&str, bool)]| Folder {
            children: names
                .iter()
                .map(|&(name, dir)| Entry {
                    name: name.into(),
                    dir,
                })
                .collect(),
            token: Cancel::default(),
            loading: false,
        };
        let roots = [PathBuf::from("/a"), PathBuf::from("/b")];
        let mut folders = HashMap::from([
            (roots[0].clone(), folder(&[("d", true), ("f", false)])),
            (PathBuf::from("/a/d"), folder(&[("x", false)])),
        ]);
        let mut tree = FileTree::default();
        tree.rebuild(&roots, &folders);
        assert_eq!(tree.row(2, &folders), ("/a/d/x".into(), false, 2));
        assert_eq!(tree.row(3, &folders).0, Path::new("/a/f"));
        folders.remove(Path::new("/a/d"));
        tree.rebuild(&roots, &folders);
        assert_eq!(tree.row(2, &folders).0, Path::new("/a/f"));
        assert_eq!(
            tree.row(tree.len - 1, &folders),
            (roots[1].clone(), true, 0)
        );
    }
}
