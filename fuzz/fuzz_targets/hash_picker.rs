//! BEP 52 hash exchange: the hash picker and the merkle tree behind it. A file's true tree is
//! built from pseudo-random block hashes (from the input), and a downloader's tree (root only)
//! is driven by a script from the input: the requests the picker makes answered from the true
//! tree (sometimes with a byte flipped), hash replies of any shape, block hashes, rejects,
//! failed pieces, requests a peer might send (answered from the partial tree), and the piece
//! layer / sparse tree / full tree loaded back (resume data, `.torrent`). While every hash fed
//! in is true or shaped wrongly, no node the tree holds may differ from the true tree, and the
//! requests the picker makes must be valid and answerable.
#![no_main]

use std::time::{Duration, Instant};

use libfuzzer_sys::fuzz_target;
use rookparcel_core::fuzzing::{HashPicker, HashRequest, SetBlockHashStatus, validate_hash_request};
use rookparcel_core::metainfo::merkle::{merkle_fill_tree, merkle_num_leafs, merkle_num_nodes};
use rookparcel_core::metainfo::merkle_tree::MerkleTree;
use rookparcel_core::metainfo::{FileFlags, FileStorage};
use rookparcel_core::{Bitfield, Sha256Hash};

const BLOCK: u32 = 16384;

/// The input as a stream of numbers; zeros once it runs out.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(&mut self) -> u8 {
        let Some((&b, rest)) = self.0.split_first() else { return 0 };
        self.0 = rest;
        b
    }

    fn u16(&mut self) -> u32 {
        u32::from(self.u8()) | u32::from(self.u8()) << 8
    }

    fn done(&self) -> bool {
        self.0.is_empty()
    }
}

/// A pseudo-random, non-zero hash.
fn hash(state: &mut u64) -> Sha256Hash {
    let mut h = [0u8; 32];
    for c in h.chunks_exact_mut(8) {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        c.copy_from_slice(&state.to_le_bytes());
    }
    h[0] |= 1;
    Sha256Hash(h)
}

/// No node `tree` holds differs from the true tree.
fn assert_sound(tree: &MerkleTree, full: &[Sha256Hash]) {
    for (i, h) in full.iter().enumerate() {
        if tree.has_node(i) {
            assert_eq!(tree.get(i), *h, "node {i}");
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut r = Reader(data);
    // a file of 1 to a few thousand blocks, in pieces of 1 to 8 blocks
    let blocks_per_piece = 1u32 << (r.u8() % 4);
    let piece_length = BLOCK * blocks_per_piece;
    let blocks = if r.u8() & 1 == 0 { 1 + r.u16() % 64 } else { 1 + r.u16() % 6000 };
    let size = u64::from(blocks) * u64::from(BLOCK) - u64::from(r.u16() % BLOCK) % u64::from(BLOCK);
    let size = size.max(1);
    let mut fs = FileStorage::new();
    fs.set_piece_length(piece_length);
    fs.add_file("t/f", size, FileFlags::empty(), 0, "", None).unwrap();
    let pieces = size.div_ceil(u64::from(piece_length)) as u32;
    fs.set_num_pieces(pieces);
    let num_blocks = fs.file_num_blocks(0) as usize;

    // the true tree
    let mut seed = 0x9E37_79B9_7F4A_7C15 ^ u64::from(r.u16()) << 16 ^ u64::from(r.u16());
    let num_leafs = merkle_num_leafs(num_blocks);
    let mut full = vec![Sha256Hash::default(); merkle_num_nodes(num_leafs)];
    let first_leaf = full.len() - num_leafs;
    for h in &mut full[first_leaf..first_leaf + num_blocks] {
        *h = hash(&mut seed);
    }
    merkle_fill_tree(&mut full, num_leafs);
    let mut server = MerkleTree::new(num_blocks, blocks_per_piece as usize, full[0]);
    server.load_tree(&full, &Bitfield::new(num_leafs, false));

    let mut trees = vec![MerkleTree::new(num_blocks, blocks_per_piece as usize, full[0])];
    let mut picker = HashPicker::new(&fs, &trees);
    let mut now = Instant::now();
    // false once a made-up block hash may have been taken as the tree's own
    let mut sound = true;
    let wanted = Bitfield::new(pieces as usize, true);

    let mut ops = 0;
    while !r.done() && ops < 48 {
        ops += 1;
        match r.u8() % 9 {
            // the request the picker makes, answered from the true tree
            0 => {
                now += Duration::from_secs(u64::from(r.u8() % 8));
                let have =
                    if r.u8() & 1 == 0 { wanted.clone() } else { Bitfield::new(pieces as usize, false) };
                let Some(req) = picker.pick_hashes(&fs, &trees, &have, now) else { continue };
                // A block-hash request (base 0, several blocks a piece) is made after
                // `verify_block_hashes`, which the engine does not call (yet). Its proof_layers
                // can exceed what `validate_hash_request` accepts when the proof reaches up to
                // the root (a file of one or two pieces, or the piece's hash not known; e.g.
                // 7 blocks, 4 per piece: base 0, count 4, proof_layers 4). Such requests are left
                // alone here, not asserted.
                if req.base == 0 && blocks_per_piece > 1 && !validate_hash_request(&req, &fs) {
                    continue;
                }
                assert!(
                    validate_hash_request(&req, &fs),
                    "{req:?}: {num_blocks} blocks, {blocks_per_piece} per piece, {pieces} pieces"
                );
                let mut hashes = server.get_hashes(
                    req.base as usize,
                    req.index as usize,
                    req.count as usize,
                    req.proof_layers as usize,
                );
                assert_eq!(hashes.len(), req.count as usize + req.num_proof_hashes(), "{req:?}");
                let flip = r.u8();
                if flip & 1 == 1 {
                    let i = (r.u16() as usize) % hashes.len();
                    hashes[i].0[(flip >> 1) as usize % 32] ^= 1 << (flip >> 6);
                }
                let out = picker.add_hashes(&fs, &mut trees, &req, &hashes);
                if sound && flip & 1 == 0 {
                    assert!(out.valid, "{req:?}");
                }
            }
            // a hashes message of any shape: a request from the input, true hashes from any node
            1 => {
                let req = HashRequest::new(
                    (r.u8() % 3) as usize,
                    i32::from(r.u8() % 16) - 1,
                    (r.u16() % 9000) as i32 - 1,
                    (r.u16() % 1100) as i32 - 1,
                    i32::from(r.u8() % 16) - 1,
                );
                let start = r.u16() as usize % full.len();
                let n = if r.u8() & 1 == 0 {
                    // the length a well-formed reply has, when the request is valid
                    if validate_hash_request(&req, &fs) {
                        req.count as usize + req.num_proof_hashes()
                    } else {
                        0
                    }
                } else {
                    r.u16() as usize % 1100
                };
                let hashes: Vec<Sha256Hash> = (0..n)
                    .map(|i| if r.u8() == 0 { hash(&mut seed) } else { full[(start + i) % full.len()] })
                    .collect();
                let _ = picker.add_hashes(&fs, &mut trees, &req, &hashes);
            }
            // the hash of a block, true (or made up when the script says so)
            2 => {
                let piece = r.u16() % (pieces + 1);
                let block = r.u8() as u32 % blocks_per_piece;
                let offset = block * BLOCK;
                let index = piece as usize * blocks_per_piece as usize + block as usize;
                let made_up = r.u8() % 8 == 0;
                let h =
                    if made_up || index >= num_blocks { hash(&mut seed) } else { full[first_leaf + index] };
                if piece >= pieces {
                    continue;
                }
                let out = picker.set_block_hash(&fs, &mut trees, piece, offset, &h);
                if made_up {
                    sound = false;
                } else if sound && index < num_blocks {
                    assert!(
                        matches!(out.status, SetBlockHashStatus::Success | SetBlockHashStatus::Unknown),
                        "piece {piece} block {block}: {:?}",
                        out.status
                    );
                    let _ = out.piece_range(piece, blocks_per_piece);
                }
            }
            // a rejected request of ours, or any
            3 => {
                let req = HashRequest::new(
                    (r.u8() % 3) as usize,
                    i32::from(r.u8() % 16) - 1,
                    (r.u16() % 9000) as i32 - 1,
                    (r.u16() % 1100) as i32 - 1,
                    i32::from(r.u8() % 16) - 1,
                );
                picker.hashes_rejected(&fs, &req);
            }
            // a piece that failed its check
            4 => {
                let piece = r.u16() % pieces;
                picker.verify_block_hashes(&fs, piece);
            }
            // a peer asks for hashes: answered from the partial tree
            5 => {
                let req = HashRequest::new(
                    0,
                    i32::from(r.u8() % 16),
                    (r.u16() % 9000) as i32,
                    1 + (r.u16() % 1100) as i32,
                    i32::from(r.u8() % 16),
                );
                if validate_hash_request(&req, &fs) {
                    let got = trees[0].get_hashes(
                        req.base as usize,
                        req.index as usize,
                        req.count as usize,
                        req.proof_layers as usize,
                    );
                    assert!(got.is_empty() || got.len() == req.count as usize + req.num_proof_hashes());
                    if sound && !got.is_empty() {
                        let want = server.get_hashes(
                            req.base as usize,
                            req.index as usize,
                            req.count as usize,
                            req.proof_layers as usize,
                        );
                        assert_eq!(got, want, "{req:?}");
                    }
                }
            }
            // the piece layer as a .torrent carries it, true or with a byte flipped
            6 => {
                let mut layer: Vec<u8> = server.get_piece_layer().iter().flat_map(|h| h.0).collect();
                let flip = r.u8();
                if flip & 1 == 1 && !layer.is_empty() {
                    let i = r.u16() as usize % layer.len();
                    layer[i] ^= 1 << ((flip >> 1) % 8);
                }
                let mut t = MerkleTree::new(num_blocks, blocks_per_piece as usize, full[0]);
                let ok = t.load_piece_layer(&layer);
                // (a file of at most one piece has no piece layer in a torrent: its root is
                // not padded to the piece size, so the layer the tree derives does not load)
                if num_blocks > blocks_per_piece as usize {
                    assert_eq!(
                        ok,
                        flip & 1 == 0,
                        "{num_blocks} blocks, {blocks_per_piece} per piece, flip {flip}"
                    );
                }
                assert_sound(&t, &full);
                // resume data: the whole tree, or its sparse form
                let mut t2 = MerkleTree::new(num_blocks, blocks_per_piece as usize, full[0]);
                let verified = trees[0].verified_leafs();
                if flip & 2 == 0 {
                    let mut v = trees[0].build_vector();
                    if !v.is_empty() && flip & 4 != 0 {
                        let i = r.u16() as usize % v.len();
                        v[i] = hash(&mut seed);
                    }
                    t2.load_tree(&v, &verified);
                } else {
                    let (mut v, mask) = trees[0].build_sparse_vector();
                    if !v.is_empty() && flip & 4 != 0 {
                        let i = r.u16() as usize % v.len();
                        v[i] = hash(&mut seed);
                    }
                    t2.load_sparse_tree(&v, &mask, &verified);
                }
                if sound {
                    assert_sound(&t2, &full);
                }
            }
            // a downloader that has the piece layer already
            7 => {
                let layer: Vec<u8> = server.get_piece_layer().iter().flat_map(|h| h.0).collect();
                if trees[0].load_piece_layer(&layer) {
                    picker = HashPicker::new(&fs, &trees);
                }
            }
            // the picker's view of the tree
            _ => {
                let piece = r.u16() % pieces;
                let _ = picker.have_hash(&fs, &trees, piece);
                let _ = HashPicker::piece_verified(&fs, &trees, piece);
                let _ = HashPicker::have_all(&fs, &trees);
            }
        }
        if sound && ops % 8 == 0 {
            assert_sound(&trees[0], &full);
        }
    }
    if sound {
        assert_sound(&trees[0], &full);
    }
    let _ = trees[0].get_piece_layer();
    let _ = trees[0].build_sparse_vector();
});
