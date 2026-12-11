import { serialize } from 'serde';
import * as json from 'serde_json';
import { local } from './local';

namespace inner {
    const INNER_LIMIT = 1;
}

export * from './external';

export function parse(): number {
    return 0;
}

export class Point {
    x: number;
}

export interface Shape {}

const LIMIT = 1;

class Area implements Shape {
    area(): number {
        return 0;
    }
}

function build(): Point {
    helper();
    return new Point();
}
