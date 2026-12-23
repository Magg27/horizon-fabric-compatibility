use crate::heap::Heap;
use crate::value::{JavaObject, Value};
use std::collections::HashMap;

const K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];
const SHIFT: [[u32; 4]; 4] = [
    [7, 12, 17, 22],
    [5, 9, 14, 20],
    [4, 11, 16, 23],
    [6, 10, 15, 21],
];
struct Md5 {
    state: [u32; 4],
    buffer: [u8; 64],
    used: usize,
    bytes: u64,
}
impl Md5 {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            buffer: [0; 64],
            used: 0,
            bytes: 0,
        }
    }
    fn block(&mut self, block: &[u8; 64]) {
        let words = std::array::from_fn::<_, 16, _>(|i| {
            u32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let [mut a, mut b, mut c, mut d] = self.state;
        for (i, constant) in K.iter().enumerate() {
            let (mix, index) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let next = b.wrapping_add(
                a.wrapping_add(mix)
                    .wrapping_add(*constant)
                    .wrapping_add(words[index])
                    .rotate_left(SHIFT[i / 16][i % 4]),
            );
            a = d;
            d = c;
            c = b;
            b = next;
        }
        for (old, value) in self.state.iter_mut().zip([a, b, c, d]) {
            *old = old.wrapping_add(value);
        }
    }
    fn update(&mut self, mut input: &[u8]) {
        self.bytes = self.bytes.wrapping_add(input.len() as u64);
        if self.used != 0 {
            let count = (64 - self.used).min(input.len());
            self.buffer[self.used..self.used + count].copy_from_slice(&input[..count]);
            self.used += count;
            input = &input[count..];
            if self.used != 64 {
                return;
            }
            let block = self.buffer;
            self.block(&block);
            self.used = 0;
        }
        while input.len() >= 64 {
            self.block(input[..64].try_into().unwrap());
            input = &input[64..];
        }
        self.buffer[..input.len()].copy_from_slice(input);
        self.used = input.len();
    }
    fn finish(mut self) -> [u8; 16] {
        let length = self.bytes.wrapping_mul(8).to_le_bytes();
        let count = if self.used < 56 {
            56 - self.used
        } else {
            120 - self.used
        };
        let mut padding = [0; 64];
        padding[0] = 0x80;
        self.update(&padding[..count]);
        self.update(&length);
        std::array::from_fn(|i| self.state[i / 4].to_le_bytes()[i % 4])
    }
}
pub(crate) fn name_uuid_from_bytes(heap: &mut Heap, value: &Value) -> Option<Value> {
    let JavaObject::Array { elements, .. } = heap.get(value.as_obj()?)? else {
        return None;
    };
    let input: Vec<u8> = elements.iter().map(|value| value.as_int() as u8).collect();
    let mut digest = Md5::new();
    digest.update(&input);
    let mut bytes = digest.finish();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let most = i64::from_be_bytes(bytes[..8].try_into().unwrap());
    let least = i64::from_be_bytes(bytes[8..].try_into().unwrap());
    let id = heap.alloc(JavaObject::Instance {
        class_name: "java/util/UUID".into(),
        fields: HashMap::from([
            ("mostSigBits".into(), Value::Long(most)),
            ("leastSigBits".into(), Value::Long(least)),
        ]),
    });
    Some(Value::Object(Some(id)))
}
