use std::marker::PhantomData;

pub struct FnWrap<Input, Parsed, Output, Error, Parse, Call>
where
    Parse: Fn(Input) -> Result<Parsed, Error>,
    Call: Fn(Parsed) -> Output,
{
    parse: Parse,
    call: Call,
    _marker: PhantomData<(Input, Parsed, Output, Error)>,
}

pub fn fn_wrap<Input, Parsed, Output, Error, Parse, Call>(
    parse: Parse,
    call: Call,
) -> FnWrap<Input, Parsed, Output, Error, Parse, Call>
where
    Parse: Fn(Input) -> Result<Parsed, Error>,
    Call: Fn(Parsed) -> Output,
{
    FnWrap { parse, call, _marker: PhantomData }
}

impl<Input, Parsed, Output, Error, Parse, Call> FnWrap<Input, Parsed, Output, Error, Parse, Call>
where
    Parse: Fn(Input) -> Result<Parsed, Error>,
    Call: Fn(Parsed) -> Output,
{
    pub fn call(&self, input: Input) -> Result<Output, Error> {
        let parsed = (self.parse)(input)?;
        Ok((self.call)(parsed))
    }

    pub fn force(&self, input: Parsed) -> Output {
        (self.call)(input)
    }
}
