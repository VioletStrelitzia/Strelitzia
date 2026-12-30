// Use only inside the private mkdtemp directory of one smoke test.
// Register individual generated files. Reports and user data are never scanned.
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const sha = data => createHash('sha256').update(data).digest('hex');

export class Fixtures {
    #root;
    #files = new Map();

    constructor(root) {
        if (!path.isAbsolute(root) || fs.realpathSync(root) !== root) {
            throw Error('Expected a private directory without symlinks');
        }
        this.#root = root + path.sep;
    }

    #stat(file) {
        if (!file.startsWith(this.#root) || fs.realpathSync(file) !== file) {
            throw Error('Fixture outside test directory');
        }
        const info = fs.lstatSync(file, {bigint:true});
        if (!info.isFile() || info.nlink !== 1n) throw Error('Not a private fixture');
        return info;
    }

    // Saving and undoing can replace an inode. For a generated input the
    // authoritative identity is its exact original byte sequence.
    input(file, contents) {
        this.#stat(file);
        this.#files.set(file, {digest:sha(contents)});
    }

    // Captured PNGs must also retain the identity seen just after creation.
    capture(file) {
        const {dev, ino} = this.#stat(file);
        this.#files.set(file, {dev, ino, digest:sha(fs.readFileSync(file))});
    }

    finish() {
        if (process.env.VIOLET_EPHEMERAL_FIXTURES === '0') return 0;
        const verified = [];
        for (const [file, original] of this.#files) {
            const info = this.#stat(file);
            if ((original.ino !== undefined && (info.dev !== original.dev || info.ino !== original.ino))
                || sha(fs.readFileSync(file)) !== original.digest) {
                throw Error('Generated fixture changed, preserving diagnostics');
            }
            verified.push([file, info]);
        }
        for (const [file, before] of verified) {
            const now = this.#stat(file);
            if (before.ino !== now.ino || before.dev !== now.dev || before.ctimeNs !== now.ctimeNs) {
                throw Error('File changed during fixture cleanup');
            }
            fs.unlinkSync(file);
        }
        this.#files.clear();
        return verified.length;
    }
}
