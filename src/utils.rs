/* We have a couple places where the type logic provides us with what will become a variable
binding if only it knew about variable bindings. So, we provide a utility to do the mapping
here in slightly less code space. This is actually totally generic about types since it's
just a map function on vectors of pairs. */

pub fn map_second<N, X, Y, F>(src_vec: Vec<(N, X)>, f: F) -> Vec<(N, Y)>
where
    F: Fn(X) -> Y,
{
    src_vec.into_iter().map(|(n, x)| (n, f(x))).collect()
}
